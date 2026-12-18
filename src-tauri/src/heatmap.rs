//! Background IPC adapter for one public-data chart. Invalidating a revision
//! cancels both queued tasks and in-progress replays at the next sample.
use crypto_coin_tool::liquidation_model::{Mark, Model, OpenInterest, Params};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Default)]
pub struct Service {
    model: Arc<Mutex<Model>>,
    revision: Arc<AtomicU64>,
}

impl Service {
    fn next(&self, label: &str) -> Result<u64, String> {
        if label != "main" {
            return Err("热力图仅供主窗口使用".into());
        }
        Ok(self.revision.fetch_add(1, Ordering::SeqCst).wrapping_add(1))
    }
}

#[tauri::command]
pub async fn heatmap_calculate(
    window: tauri::WebviewWindow,
    service: tauri::State<'_, Service>,
    oi: Vec<OpenInterest>,
    marks: Vec<Mark>,
    params: Params,
    cutoff: u64,
) -> Result<tauri::ipc::Response, String> {
    let ticket = service.next(window.label())?;
    let revision = service.revision.clone();
    let mut model = service.model.clone().lock_owned().await;
    let current = move || revision.load(Ordering::SeqCst) == ticket;
    if !current() {
        return Err("热力图计算已取消".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let report = model.calculate(&oi, &marks, params, cutoff, &current)?;
        // Tauri treats a String response as pre-serialized JSON. Keep all
        // sparse grid serialization off the UI and async worker threads.
        let body = serde_json::to_string(&report).map_err(|_| "清算热力图编码失败".to_string())?;
        if !current() {
            return Err("热力图计算已取消".into());
        }
        Ok(tauri::ipc::Response::new(body))
    })
    .await
    .map_err(|_| "清算热力图后台任务中断".to_string())?
}

#[tauri::command]
pub async fn heatmap_clear(
    window: tauri::WebviewWindow,
    service: tauri::State<'_, Service>,
) -> Result<(), String> {
    let ticket = service.next(window.label())?;
    let mut model = service.model.lock().await;
    if ticket == service.revision.load(Ordering::SeqCst) {
        *model = Model::default();
    }
    Ok(())
}
