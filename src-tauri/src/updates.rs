use serde::Serialize;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, Runtime, State, Url};
use tauri_plugin_updater::{Config, Error, Update, UpdaterExt};

const CHECK_TIMEOUT: Duration = Duration::from_secs(8);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);
const RELEASES_PAGE: &str = "https://github.com/yangbuyiya/Crypto-Coin-Tool/releases";

pub struct Updates {
    config: Config,
    stage: Mutex<Stage>,
}

#[derive(Default)]
enum Stage {
    #[default]
    Idle,
    Checking,
    Current,
    Available(Box<Candidate>, Option<&'static str>),
    Downloading(Release, Progress),
    InstallFailed(Box<Candidate>, Vec<u8>, String),
    Installing(Release),
    CheckFailed,
}

struct Candidate {
    update: Update,
    source: usize,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    current_version: String,
    enabled: bool,
    #[serde(flatten)]
    phase: Phase,
}

#[derive(Clone, Serialize)]
#[serde(tag = "phase", rename_all = "camelCase")]
enum Phase {
    Idle,
    Checking,
    Current,
    Available {
        #[serde(flatten)]
        release: Release,
        error: Option<&'static str>,
    },
    Downloading {
        #[serde(flatten)]
        release: Release,
        #[serde(flatten)]
        progress: Progress,
    },
    InstallFailed {
        #[serde(flatten)]
        release: Release,
        error: String,
    },
    Installing {
        #[serde(flatten)]
        release: Release,
    },
    CheckFailed,
}

#[derive(Clone, Serialize)]
struct Release {
    version: String,
    notes: Option<String>,
    date: Option<String>,
}

impl From<&Update> for Release {
    fn from(update: &Update) -> Self {
        Self {
            version: update.version.clone(),
            notes: update.body.clone(),
            date: update.date.map(|date| date.date().to_string()),
        }
    }
}

#[derive(Clone, Copy, Default, Serialize)]
struct Progress {
    received: usize,
    total: Option<u64>,
}

impl Updates {
    pub fn new<R: Runtime>(app: &AppHandle<R>) -> tauri_plugin_updater::Result<Self> {
        let config: Config = serde_json::from_value(app.config().plugins.0["updater"].clone())?;
        if config.dangerous_accept_invalid_certs
            || config.dangerous_accept_invalid_hostnames
            || config
                .endpoints
                .iter()
                .any(|url| !allowed_url(&config, url))
        {
            return Err(Error::InsecureTransportProtocol);
        }
        Ok(Self {
            config,
            stage: Mutex::default(),
        })
    }

    fn enabled(&self) -> bool {
        !self.config.pubkey.trim().is_empty() && !self.config.endpoints.is_empty()
    }

    fn status<R: Runtime>(&self, app: &AppHandle<R>) -> Status {
        Status {
            current_version: app.package_info().version.to_string(),
            enabled: self.enabled(),
            phase: self.phase(),
        }
    }

    fn emit_progress<R: Runtime>(&self, app: &AppHandle<R>) {
        let _ = app.emit("update-progress", self.status(app));
    }

    fn phase(&self) -> Phase {
        match &*self.stage.lock().unwrap() {
            Stage::Idle => Phase::Idle,
            Stage::Checking => Phase::Checking,
            Stage::Current => Phase::Current,
            Stage::CheckFailed => Phase::CheckFailed,
            Stage::Available(candidate, error) => Phase::Available {
                release: Release::from(&candidate.update),
                error: *error,
            },
            Stage::Downloading(release, progress) => Phase::Downloading {
                release: release.clone(),
                progress: *progress,
            },
            Stage::InstallFailed(candidate, _, error) => Phase::InstallFailed {
                release: Release::from(&candidate.update),
                error: error.clone(),
            },
            Stage::Installing(release) => Phase::Installing {
                release: release.clone(),
            },
        }
    }
}

fn allowed_url(config: &Config, url: &Url) -> bool {
    url.username().is_empty()
        && url.password().is_none()
        && (url.scheme() == "https"
            || (cfg!(debug_assertions)
                && config.dangerous_insecure_transport_protocol
                && url.scheme() == "http"
                && url.host_str() == Some("127.0.0.1")))
}

async fn check_source<R: Runtime>(
    app: &AppHandle<R>,
    config: &Config,
    endpoint: &Url,
) -> tauri_plugin_updater::Result<Option<Update>> {
    let https_only = endpoint.scheme() == "https";
    let update = app
        .updater_builder()
        .endpoints(vec![endpoint.clone()])?
        .timeout(CHECK_TIMEOUT)
        .version_comparator(|installed, release| {
            release.version.pre.is_empty() && release.version > installed
        })
        .configure_client(move |client| client.https_only(https_only))
        .build()?
        .check()
        .await?;
    if update
        .as_ref()
        .is_some_and(|update| !allowed_url(config, &update.download_url))
    {
        return Err(Error::InsecureTransportProtocol);
    }
    Ok(update)
}

async fn check_sources(
    app: &AppHandle,
    config: &Config,
) -> tauri_plugin_updater::Result<Option<Candidate>> {
    let mut result = Err(Error::EmptyEndpoints);
    for (source, endpoint) in config.endpoints.iter().enumerate() {
        match check_source(app, config, endpoint).await {
            Ok(Some(update)) => return Ok(Some(Candidate { update, source })),
            Ok(None) => result = Ok(None),
            Err(error) if result.is_err() => result = Err(error),
            Err(_) => {}
        }
    }
    result
}

#[tauri::command]
pub fn update_status(app: AppHandle, updates: State<'_, Updates>) -> Status {
    updates.status(&app)
}

#[tauri::command]
pub fn open_update_releases() -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows::{
            core::{w, PCWSTR},
            Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        };
        let wide: Vec<u16> = RELEASES_PAGE.encode_utf16().chain(std::iter::once(0)).collect();
        let result = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                windows::core::PCWSTR::from_raw(wide.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if result.0 as isize <= 32 {
            return Err("无法在浏览器中打开发行页".into());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let program = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        match std::process::Command::new(program).arg(RELEASES_PAGE).spawn() {
            Ok(_) => Ok(()),
            Err(_) => Err("无法在浏览器中打开发行页".into()),
        }
    }
}

#[tauri::command]
pub async fn check_updates(app: AppHandle, silent: bool) -> Status {
    let updates = app.state::<Updates>();
    let started = {
        let mut stage = updates.stage.lock().unwrap();
        let started = updates.enabled()
            && !matches!(
                *stage,
                Stage::Checking
                    | Stage::Downloading(..)
                    | Stage::InstallFailed(..)
                    | Stage::Installing(..)
            );
        if started {
            *stage = Stage::Checking;
        }
        started
    };
    if started {
        let result = check_sources(&app, &updates.config).await;
        *updates.stage.lock().unwrap() = match result {
            Ok(Some(update)) => Stage::Available(Box::new(update), None),
            Ok(None) => Stage::Current,
            Err(error) => {
                eprintln!("无法检查版本更新：{error}");
                if silent {
                    Stage::Idle
                } else {
                    Stage::CheckFailed
                }
            }
        };
    }
    updates.status(&app)
}

async fn download<R: Runtime>(
    app: &AppHandle<R>,
    update: &mut Update,
) -> tauri_plugin_updater::Result<Vec<u8>> {
    update.timeout = Some(DOWNLOAD_TIMEOUT);
    let updates = app.state::<Updates>();
    let mut last_event = None;
    update
        .download(
            |received, total| {
                if let Stage::Downloading(_, progress) = &mut *updates.stage.lock().unwrap() {
                    progress.received += received;
                    progress.total = total;
                }
                let now = Instant::now();
                if last_event.is_none_or(|last| now - last >= Duration::from_millis(100)) {
                    last_event = Some(now);
                    updates.emit_progress(app);
                }
            },
            || {},
        )
        .await
}

async fn download_with_fallback<R: Runtime>(
    app: &AppHandle<R>,
    config: &Config,
    candidate: &mut Candidate,
) -> tauri_plugin_updater::Result<Vec<u8>> {
    let mut failure = match download(app, &mut candidate.update).await {
        Err(error @ (Error::Network(_) | Error::Reqwest(_))) => error,
        result => return result,
    };
    for (source, endpoint) in config.endpoints.iter().enumerate() {
        if source == candidate.source {
            continue;
        }
        let Ok(Some(mut alternate)) = check_source(app, config, endpoint).await else {
            continue;
        };
        if alternate.version != candidate.update.version
            || alternate.target != candidate.update.target
            || alternate.signature.trim() != candidate.update.signature.trim()
        {
            continue;
        }
        let updates = app.state::<Updates>();
        if let Stage::Downloading(_, progress) = &mut *updates.stage.lock().unwrap() {
            *progress = Progress::default();
        }
        updates.emit_progress(app);
        match download(app, &mut alternate).await {
            Ok(bytes) => {
                *candidate = Candidate {
                    update: alternate,
                    source,
                };
                return Ok(bytes);
            }
            Err(error @ (Error::Network(_) | Error::Reqwest(_))) => failure = error,
            Err(error) => return Err(error),
        }
    }
    Err(failure)
}

fn download_message(error: &Error) -> &'static str {
    match error {
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::MissingSignedVersion
        | Error::SignedVersionMismatch { .. } => "安装包签名验证失败。请重试或打开发布页。",
        _ => "下载更新失败。请重试或打开发布页。",
    }
}

async fn run_update<R: Runtime>(
    app: &AppHandle<R>,
    version: &str,
    install: impl FnOnce(&Update, &[u8]) -> Result<(), String>,
) -> Result<Status, String> {
    let updates = app.state::<Updates>();
    let (mut candidate, verified_bytes) = {
        let mut stage = updates.stage.lock().unwrap();
        let (candidate, retry_install) = match &*stage {
            Stage::Available(candidate, _) => (candidate, false),
            Stage::InstallFailed(candidate, ..) => (candidate, true),
            Stage::Downloading(..) | Stage::Installing(..) => return Err("更新正在进行".into()),
            _ => return Err("当前没有可安装的更新".into()),
        };
        if candidate.update.version != version {
            return Err("可用版本已变化，请重新选择更新。".into());
        }
        let release = Release::from(&candidate.update);
        let active = if retry_install {
            Stage::Installing(release)
        } else {
            Stage::Downloading(release, Progress::default())
        };
        match std::mem::replace(&mut *stage, active) {
            Stage::Available(candidate, _) => (candidate, None),
            Stage::InstallFailed(candidate, bytes, _) => (candidate, Some(bytes)),
            _ => unreachable!(),
        }
    };
    updates.emit_progress(app);

    let bytes = match verified_bytes {
        Some(bytes) => bytes,
        None => match download_with_fallback(app, &updates.config, &mut candidate).await {
            Ok(bytes) => {
                *updates.stage.lock().unwrap() =
                    Stage::Installing(Release::from(&candidate.update));
                updates.emit_progress(app);
                bytes
            }
            Err(error) => {
                eprintln!("无法下载版本更新：{error}");
                *updates.stage.lock().unwrap() =
                    Stage::Available(candidate, Some(download_message(&error)));
                return Ok(updates.status(app));
            }
        },
    };
    // A successful Windows handoff exits this process.
    if let Err(error) = install(&candidate.update, &bytes) {
        *updates.stage.lock().unwrap() = Stage::InstallFailed(candidate, bytes, error);
    }
    Ok(updates.status(app))
}

#[tauri::command]
pub async fn apply_update(app: AppHandle, version: String) -> Result<Status, String> {
    run_update(&app, &version, |update, bytes| {
        crate::widget_window::save_before_exit(&app)
            .map_err(|error| format!("无法保存窗口设置：{error}"))?;
        update.install(bytes).map_err(|error| {
            eprintln!("无法安装版本更新：{error}");
            "无法安装版本更新。请重试或打开发布页。".to_string()
        })?;
        // Windows 交给 NSIS 安装器后进程自然退出；macOS 已就地替换 .app，
        // 需要立即重启载入新版本（restart 不返回）。
        #[cfg(target_os = "macos")]
        app.restart();
        #[cfg(not(target_os = "macos"))]
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::io::{Read, Write};
    use std::net::TcpListener;

    // Tauri CLI signature for these fixture bytes, bound to version 0.1.1.
    const PACKAGE: &str = "tick test package";
    const PUBLIC_KEY: &str = concat!(
        "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEM0MjhFNDM3QTA4MUQ0RUEK",
        "UldUcTFJR2dOK1FveE9aV3NMV2E1UDdkQ1prdVFkVzZCZWVHZzdWcFAzT1RSYS8xajJyeGt4UCsK"
    );
    const SIGNATURE: &str = concat!(
        "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkK",
        "UlVUcTFJR2dOK1FveENxbk8ySmU4Z2xEaGdNSkl6WFdGajQ0L2lOMUNnRlZINjljcndsOGF2eW9ESDRhbitzYjY5TmlDZ3JkNitrSGFHMFlGaGdjbmUrSkhFaksvUENDQ0F3PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk2OTUxNzYxCWZpbGU6Zml4dHVyZS5leGUJdmVyc2lvbjowLjEuMQo2NU45NyswUEY1ajdBN0dvOXRkRzMvNWRxZ3ZYWktqQjdtbWw4QUZPektkdkduSUk1S2o0RlNxdkZxMmM5Sm0ycys1TVl5NFR1REVET3ExcjV6RTBBdz09Cg=="
    );

    #[tokio::test]
    async fn one_click_verifies_version_and_signature_and_reuses_verified_bytes_after_failure() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = Url::parse(&format!(
            "http://{}/latest.json",
            listener.local_addr().unwrap()
        ))
        .unwrap();
        let package_url = endpoint.join("fixture.exe").unwrap();
        let mut context = tauri::test::mock_context(tauri::test::noop_assets());
        context.config_mut().plugins.0.insert(
            "updater".into(),
            json!({
                "pubkey": PUBLIC_KEY,
                "dangerousInsecureTransportProtocol": true,
                "requireSignedVersion": true,
                "endpoints": [endpoint.as_str()]
            }),
        );
        let app = tauri::test::mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .build(context)
            .unwrap();
        app.manage(Updates::new(app.handle()).unwrap());
        let updates = app.state::<Updates>();
        let (requested, started) = tokio::sync::oneshot::channel();
        let (allow_download, resume) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let mut requested = Some(requested);
            let mut reply = |body: &str, length: usize, kind: &str| {
                let (mut connection, _) = listener.accept().unwrap();
                connection
                    .set_read_timeout(Some(Duration::from_secs(4)))
                    .unwrap();
                let mut request = [0; 2048];
                assert!(connection.read(&mut request).unwrap() > 0);
                if kind == "held" {
                    requested.take().unwrap().send(()).unwrap();
                    resume.recv_timeout(Duration::from_secs(4)).unwrap();
                }
                write!(connection, "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}", if kind == "json" { "application/json" } else { "application/octet-stream" }).unwrap();
            };
            let manifest = |version| {
                json!({
                "version": version,
                "platforms": {"windows-x86_64": {"url": package_url.as_str(), "signature": SIGNATURE}}
            }).to_string()
            };
            let valid = manifest("0.1.1");
            reply(&valid, valid.len(), "json");
            reply("partial", PACKAGE.len(), "package");
            reply("tampered package", "tampered package".len(), "package");
            let wrong_version = manifest("0.1.2");
            reply(&wrong_version, wrong_version.len(), "json");
            reply(PACKAGE, PACKAGE.len(), "package");
            reply(&valid, valid.len(), "json");
            reply(PACKAGE, PACKAGE.len(), "held");
        });

        let available = || async {
            let candidate = check_source(app.handle(), &updates.config, &endpoint)
                .await
                .unwrap()
                .unwrap();
            *updates.stage.lock().unwrap() = Stage::Available(
                Box::new(Candidate {
                    update: candidate,
                    source: 0,
                }),
                None,
            );
        };
        let unexpected_install =
            |_: &Update, _: &[u8]| panic!("unverified package reached installation");
        available().await;
        assert!(run_update(app.handle(), "0.1.2", unexpected_install)
            .await
            .is_err());
        let result = run_update(app.handle(), "0.1.1", unexpected_install)
            .await
            .unwrap();
        assert!(matches!(
            result.phase,
            Phase::Available {
                error: Some("下载更新失败。请重试或打开发布页。"),
                ..
            }
        ));
        let result = run_update(app.handle(), "0.1.1", unexpected_install)
            .await
            .unwrap();
        assert!(matches!(
            result.phase,
            Phase::Available {
                error: Some("安装包签名验证失败。请重试或打开发布页。"),
                ..
            }
        ));

        available().await;
        let result = run_update(app.handle(), "0.1.2", unexpected_install)
            .await
            .unwrap();
        assert!(matches!(
            result.phase,
            Phase::Available {
                error: Some("安装包签名验证失败。请重试或打开发布页。"),
                ..
            }
        ));

        available().await;
        let attempt = run_update(app.handle(), "0.1.1", |update, bytes| {
            assert_eq!(update.version, "0.1.1");
            assert_eq!(bytes, PACKAGE.as_bytes());
            Err("fixture handoff failed".into())
        });
        let duplicate = async {
            started.await.unwrap();
            assert!(matches!(updates.phase(), Phase::Downloading { .. }));
            assert!(run_update(app.handle(), "0.1.1", unexpected_install)
                .await
                .is_err());
            allow_download.send(()).unwrap();
        };
        let (result, ()) = tokio::join!(attempt, duplicate);
        assert!(
            matches!(result.unwrap().phase, Phase::InstallFailed { ref error, .. } if error == "fixture handoff failed")
        );
        server.join().unwrap();
        assert!(run_update(app.handle(), "0.1.2", unexpected_install)
            .await
            .is_err());
        let result = run_update(app.handle(), "0.1.1", |_, bytes| {
            assert_eq!(bytes, PACKAGE.as_bytes());
            Ok(())
        })
        .await
        .unwrap();
        assert!(matches!(result.phase, Phase::Installing { .. }));
    }

    #[tokio::test]
    async fn checks_manifests_with_the_tauri_updater() {
        let mut context = tauri::test::mock_context(tauri::test::noop_assets());
        context.config_mut().plugins.0.insert(
            "updater".into(),
            json!({"pubkey":"","dangerousInsecureTransportProtocol":true}),
        );
        let app = tauri::test::mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .build(context)
            .unwrap();
        let updates = Updates::new(app.handle()).unwrap();
        assert!(!updates.enabled());

        let check = |manifest: Value| {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = Url::parse(&format!(
                "http://{}/latest.json",
                listener.local_addr().unwrap()
            ))
            .unwrap();
            std::thread::spawn(move || {
                let (mut connection, _) = listener.accept().unwrap();
                connection
                    .set_read_timeout(Some(Duration::from_secs(4)))
                    .unwrap();
                let mut request = [0; 2048];
                connection.read(&mut request).unwrap();
                let body = manifest.to_string();
                write!(connection, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            });
            url
        };
        let manifest = |version: &str| {
            json!({
                "version":version,
                "platforms":{"windows-x86_64":{"url":"https://example.com/tick.exe", "signature":"fixture"}}
            })
        };
        for version in ["0.1.0", "0.0.9", "0.2.0-beta.1"] {
            let endpoint = check(manifest(version));
            assert!(check_source(app.handle(), &updates.config, &endpoint)
                .await
                .unwrap()
                .is_none());
        }
        let endpoint = check(manifest("0.1.1"));
        let candidate = check_source(app.handle(), &updates.config, &endpoint)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(candidate.version, "0.1.1");
        assert_eq!(
            candidate.download_url.as_str(),
            "https://example.com/tick.exe"
        );
        for body in [
            manifest("invalid"),
            json!({
                "version":"0.2.0",
                "platforms":{"darwin-aarch64":{"url":"https://example.com/tick.dmg","signature":"fixture"}}
            }),
        ] {
            let endpoint = check(body);
            assert!(check_source(app.handle(), &updates.config, &endpoint)
                .await
                .is_err());
        }
    }
}
