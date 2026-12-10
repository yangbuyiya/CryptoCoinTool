use serde::Serialize;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, Runtime, State, Url};
use tauri_plugin_updater::{Config, Error, Update, UpdaterExt};

const CHECK_TIMEOUT: Duration = Duration::from_secs(8);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);
const RELEASES_PAGE: windows::core::PCWSTR =
    windows::core::w!("https://github.com/yangbuyiya/Crypto-Coin-Tool/releases");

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
    Ready(Box<Candidate>, Vec<u8>),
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
    Ready {
        #[serde(flatten)]
        release: Release,
        received: usize,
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
            Stage::Ready(candidate, bytes) => Phase::Ready {
                release: Release::from(&candidate.update),
                received: bytes.len(),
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
    Status {
        current_version: app.package_info().version.to_string(),
        enabled: updates.enabled(),
        phase: updates.phase(),
    }
}

#[tauri::command]
pub fn open_update_releases() -> Result<(), String> {
    use windows::{
        core::{w, PCWSTR},
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            RELEASES_PAGE,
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

#[tauri::command]
pub async fn check_updates(app: AppHandle, silent: bool) -> Status {
    let updates = app.state::<Updates>();
    let started = {
        let mut stage = updates.stage.lock().unwrap();
        let started = updates.enabled()
            && !matches!(
                *stage,
                Stage::Checking | Stage::Downloading(..) | Stage::Ready(..) | Stage::Installing(..)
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
    update_status(app.clone(), updates)
}

async fn download(app: &AppHandle, update: &mut Update) -> tauri_plugin_updater::Result<Vec<u8>> {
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
                    let _ = app.emit("update-progress", update_status(app.clone(), app.state()));
                }
            },
            || {},
        )
        .await
}

async fn download_with_fallback(
    app: &AppHandle,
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
        let _ = app.emit("update-progress", update_status(app.clone(), updates));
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

#[tauri::command]
pub async fn download_update(app: AppHandle) -> Result<Status, String> {
    let updates = app.state::<Updates>();
    let mut candidate = {
        let mut stage = updates.stage.lock().unwrap();
        let Stage::Available(candidate, _) = &*stage else {
            return Err("当前没有可下载的更新".into());
        };
        let downloading = Stage::Downloading(Release::from(&candidate.update), Progress::default());
        let Stage::Available(candidate, _) = std::mem::replace(&mut *stage, downloading) else {
            unreachable!();
        };
        candidate
    };
    let result = download_with_fallback(&app, &updates.config, &mut candidate).await;
    *updates.stage.lock().unwrap() = match result {
        Ok(bytes) => Stage::Ready(candidate, bytes),
        Err(error) => {
            eprintln!("无法下载版本更新：{error}");
            Stage::Available(candidate, Some(download_message(&error)))
        }
    };
    Ok(update_status(app.clone(), updates))
}

#[tauri::command(async)]
pub fn install_update(app: AppHandle, version: String) -> Result<(), String> {
    let updates = app.state::<Updates>();
    let (candidate, bytes) = {
        let mut stage = updates.stage.lock().unwrap();
        let Stage::Ready(candidate, _) = &*stage else {
            return Err("请先下载更新并通过签名验证".into());
        };
        if candidate.update.version != version {
            return Err("待安装版本已变化，请重新确认".into());
        }
        let installing = Stage::Installing(Release::from(&candidate.update));
        let Stage::Ready(candidate, bytes) = std::mem::replace(&mut *stage, installing) else {
            unreachable!();
        };
        (candidate, bytes)
    };
    let result = crate::widget_window::save_before_exit(&app)
        .map_err(|error| format!("无法保存窗口设置：{error}"))
        .and_then(|_| {
            candidate.update.install(&bytes).map_err(|error| {
                eprintln!("无法安装版本更新：{error}");
                "无法启动 Windows 更新安装程序。请重试或打开发布页。".to_string()
            })
        });
    // On Windows a successful installation handoff exits the current process.
    *updates.stage.lock().unwrap() = Stage::Ready(candidate, bytes);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::io::{Read, Write};
    use std::net::TcpListener;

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
