use serde::Serialize;
use std::{sync::Mutex, time::Duration};
use tauri::{AppHandle, Manager, Runtime, State, Url};
use tauri_plugin_updater::{Config, Error, Update, UpdaterExt};

const CHECK_TIMEOUT: Duration = Duration::from_secs(8);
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
    Available(Box<Update>),
    CheckFailed,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    current_version: String,
    enabled: bool,
    #[serde(flatten)]
    phase: Phase,
}

#[derive(Serialize)]
#[serde(tag = "phase", rename_all = "camelCase")]
enum Phase {
    Idle,
    Checking,
    Current,
    Available {
        version: String,
        notes: Option<String>,
        date: Option<String>,
    },
    CheckFailed,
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
            Stage::Available(update) => Phase::Available {
                version: update.version.clone(),
                notes: update.body.clone(),
                date: update.date.map(|date| date.date().to_string()),
            },
        }
    }
}

fn allowed_url(config: &Config, url: &Url) -> bool {
    url.username().is_empty()
        && url.password().is_none()
        && (url.scheme() == "https"
            || (config.dangerous_insecure_transport_protocol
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
        let started = updates.enabled() && !matches!(*stage, Stage::Checking);
        if started {
            *stage = Stage::Checking;
        }
        started
    };
    if started {
        let result = check_source(&app, &updates.config, &updates.config.endpoints[0]).await;
        *updates.stage.lock().unwrap() = match result {
            Ok(Some(update)) => Stage::Available(Box::new(update)),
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
