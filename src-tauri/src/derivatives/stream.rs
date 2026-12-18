//! One independent public socket for the list and distribution consumers.
use super::{contract, decode};
use crypto_coin_tool::{
    market::{now_ms, Market},
    okx,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{sync::Arc, time::Duration};
use tauri::{Emitter, Manager, WebviewWindow};
use tokio::time::{sleep, timeout, Instant};
use tokio_tungstenite::tungstenite::Message;

pub(super) struct Feed {
    pub session: u64,
    pub owner: String,
    pub symbol: String,
    pub revision: u64,
}

pub(super) async fn subscribe() -> Result<okx::Socket, String> {
    let mut socket = okx::connect(okx::PUBLIC_WS).await?;
    let request =
        json!({"op":"subscribe","args":[{"channel":"liquidation-orders","instType":"SWAP"}]});
    timeout(Duration::from_secs(10), async {
        socket.send(Message::text(request.to_string())).await.ok()?;
        while let Some(Ok(frame)) = socket.next().await {
            match frame {
                Message::Ping(_) => socket.flush().await.ok()?,
                Message::Text(text) => {
                    let ack: Value = serde_json::from_str(&text).ok()?;
                    return (ack["event"] == "subscribe" && decode::channel(&ack)).then_some(());
                }
                Message::Close(_) => break,
                _ => (),
            }
        }
        None
    })
    .await
    .map_err(|_| "OKX 公开爆仓订阅超时")?
    .ok_or("OKX 未确认爆仓订阅")?;
    Ok(socket)
}

// Keep connection attempts below the public socket's 3/s budget even when a
// user rapidly turns the tool off and on again, replacing the entire task.
async fn wait_for_slot(service: &super::Service) {
    let mut next = service.next_connect.lock().await;
    if let Some(at) = *next {
        tokio::time::sleep_until(at).await;
    }
    *next = Some(Instant::now() + Duration::from_millis(400));
}

pub(super) fn fingerprint(id: &str, rows: &[Value]) -> String {
    let mut hash = Sha256::new();
    hash.update(id.as_bytes());
    hash.update(serde_json::to_vec(rows).expect("normalized JSON"));
    format!("{:x}", hash.finalize())
}

impl Feed {
    fn publish(&self, window: &WebviewWindow, state: &str, ts: u64, rows: Vec<Value>) {
        let frame_id = if rows.is_empty() {
            String::new()
        } else {
            fingerprint(&self.symbol, &rows)
        };
        let _ = window.emit("derivatives-liquidations",json!({
            "session":self.session, "owner":self.owner, "symbol":self.symbol, "revision":self.revision,
            "state":state, "ts":ts, "rows":rows, "frameId":frame_id
        }));
    }

    pub async fn run(&self, window: &WebviewWindow) {
        let market = window.state::<Arc<Market>>();
        let mut delay = 2;
        loop {
            let Ok(key) = market.chart_key(&self.owner, &self.symbol) else {
                self.publish(window, "offline", now_ms(), vec![]);
                return;
            };
            let Ok(id) = contract(key) else { return };
            self.publish(window, "connecting", now_ms(), vec![]);
            if market.verify_chart(key).await.is_ok() {
                #[cfg(debug_assertions)]
                if market.is_demo() {
                    loop {
                        let now = market.demo_clock();
                        self.publish(window, "live", now, super::demo::events(key, now));
                        sleep(Duration::from_secs(3)).await;
                    }
                }
                wait_for_slot(&window.state::<super::Service>()).await;
                if let Ok(mut socket) = subscribe().await {
                    let start = Instant::now();
                    self.publish(window, "live", now_ms(), vec![]);
                    // Includes text ping/pong. No liquidation is a normal idle period.
                    while let Some(text) = okx::next_text(&mut socket).await {
                        let Ok(frame) = serde_json::from_str::<Value>(&text) else {
                            continue;
                        };
                        let rows = decode::liquidations(&frame, id);
                        if !rows.is_empty() {
                            self.publish(window, "live", now_ms(), rows);
                        }
                    }
                    if start.elapsed() > Duration::from_secs(30) {
                        delay = 2;
                    }
                }
            }
            self.publish(window, "offline", now_ms(), vec![]);
            sleep(Duration::from_millis(
                (delay * 1000 + now_ms() % 250).min(60_000),
            ))
            .await;
            delay = (delay * 2).min(60);
        }
    }
}
