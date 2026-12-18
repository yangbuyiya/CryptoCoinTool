//! Offline fixtures for the isolated debug desktop harness and unit tests.
use super::{wire::Frame, ApiError, Page};
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc,
};
use tokio::{
    sync::mpsc::Sender,
    time::{sleep, Duration},
};

fn short_position(open: bool) -> Value {
    json!({"instType":"SWAP","instId":"BTC-USDT-SWAP","posId":"90071992547410034",
        "ctType":"linear","ctVal":"0.01","ctValCcy":"BTC","ctMult":"1",
        "posSide":"short","pos":if open {"1"} else {"0"},"mgnMode":"cross","lever":"3",
        "markPx":"65715","avgPx":"65550","upl":"-1.65","ccy":"USDT","uplRatio":"-0.0075"})
}

#[derive(Default)]
pub(super) struct Fixture {
    pub requests: AtomicUsize,
    pub offline: AtomicBool,
    pub elevated: AtomicBool,
    pub ws_down: AtomicBool,
    pub hedged: AtomicBool,
    pub filled: AtomicBool,
    pub chart_order: AtomicBool,
    pub protection_error: AtomicBool,
}

impl Fixture {
    pub async fn stream(&self, page: Option<Page>, tx: Sender<Frame>) -> Result<(), ApiError> {
        let mut hedged = self.hedged.load(Ordering::Acquire);
        let mut filled = self.filled.load(Ordering::Acquire);
        let mut step = 0;
        if self.ws_down.load(Ordering::Acquire) || self.offline.load(Ordering::Acquire) {
            return Err(ApiError::Network);
        }
        tx.send(Frame::Ready).await.map_err(|_| ApiError::Network)?;
        loop {
            sleep(Duration::from_millis(if page.is_none() { 200 } else { 80 })).await;
            if self.ws_down.load(Ordering::Acquire) || self.offline.load(Ordering::Acquire) {
                return Err(ApiError::Network);
            }
            let frame = match page {
                None => {
                    step = (step + 1) % 30;
                    let ts = chrono::Utc::now().timestamp_millis().to_string();
                    Frame::Data {
                        channel: "mark-price".into(),
                        rows: vec![
                            json!({"instId":"BTC-USDT-SWAP","markPx":(65716+step).to_string(),"ts":ts}),
                            json!({"instId":"ETH-USD-270326","markPx":(3346+step).to_string(),"ts":ts}),
                        ],
                    }
                }
                Some(Page::Summary | Page::Positions)
                    if self.hedged.load(Ordering::Acquire) != hedged =>
                {
                    hedged = !hedged;
                    Frame::Data {
                        channel: "positions".into(),
                        rows: vec![short_position(hedged)],
                    }
                }
                Some(Page::Orders) if !filled && self.filled.load(Ordering::Acquire) => {
                    filled = true;
                    Frame::Data {
                        channel: "orders".into(),
                        rows: vec![
                            json!({"instType":"SWAP","ordId":"90071992547409931","state":"filled"}),
                        ],
                    }
                }
                _ => continue,
            };
            tx.send(frame).await.map_err(|_| ApiError::Network)?;
        }
    }

    pub fn isolated() -> Option<Arc<Self>> {
        [
            "CRYPTO_COIN_TOOL_DEMO",
            "CRYPTO_COIN_TOOL_TEST_CONFIG",
            "CRYPTO_COIN_TOOL_DEMO_ACCOUNT",
        ]
        .iter()
        .all(|name| std::env::var_os(name).is_some())
        .then(|| Arc::new(Self::default()))
    }

    pub fn response(&self, path: &str) -> Value {
        self.requests.fetch_add(1, Ordering::Relaxed);
        if self.offline.load(Ordering::Relaxed) {
            return json!({"code":"50011","msg":"raw response should not reach UI"});
        }
        let rows = if path == "/api/v5/account/config" {
            let permission = if self.elevated.load(Ordering::Relaxed) {
                "read_only,trade"
            } else {
                "read_only"
            };
            json!([{"perm":permission}])
        } else if path.starts_with("/api/v5/account/positions?") {
            if path.contains("instType=SWAP") {
                let mut rows = json!([{"instType":"SWAP","instId":"BTC-USDT-SWAP","posId":"90071992547410033",
                    "ctType":"linear","ctVal":"0.01","ctValCcy":"BTC","ctMult":"1",
                    "posSide":"long","pos":"2","mgnMode":"cross","lever":"5","avgPx":"65100",
                    "markPx":"65715","upl":"12.31415","ccy":"USDT","uplRatio":"0.0472","liqPx":"52314.56"}]);
                if self.hedged.load(Ordering::Relaxed) {
                    rows.as_array_mut().unwrap().push(short_position(true));
                }
                rows
            } else {
                json!([{"instType":"FUTURES","instId":"ETH-USD-270326","posId":"90071992547410037",
                    "ctType":"inverse","ctVal":"10","ctValCcy":"USD","ctMult":"1",
                    "posSide":"net","pos":"-7","mgnMode":"isolated","lever":"3","avgPx":"3250",
                    "markPx":"3345","upl":"-0.00687","ccy":"ETH","uplRatio":"-0.0852"}])
            }
        } else if path.contains("instType=FUTURES") && path.contains("ordType=conditional") {
            json!([{"instType":"FUTURES","instId":"ETH-USD-270326","algoId":"90071992547409954",
                "ordType":"oco","side":"buy","posSide":"net","state":"live","sz":"7","reduceOnly":true,
                "tpTriggerPx":"3021.6","tpTriggerPxType":"index","tpOrdPx":"3020",
                "slTriggerPx":"3512.8","slTriggerPxType":"mark","slOrdPx":"-1","cTime":"1796609999000"}])
        } else if !path.contains("instType=SWAP") {
            json!([])
        } else if path.starts_with("/api/v5/trade/orders-pending?") {
            if self.filled.load(Ordering::Relaxed) {
                return json!({"code":"0","data":[]});
            }
            let price = if self.chart_order.load(Ordering::Acquire) {
                "120"
            } else {
                "65010"
            };
            json!([{"instType":"SWAP","instId":"BTC-USDT-SWAP","ordId":"90071992547409931",
                "ordType":"limit","sz":"10","accFillSz":"4","px":price,"side":"buy","posSide":"long",
                "state":"partially_filled","reduceOnly":"false","cTime":"1796610000000",
                "attachAlgoOrds":[{"slTriggerPx":"61234.56","slTriggerPxType":"mark","slOrdPx":"-1"}]}])
        } else if path.contains("ordType=conditional") {
            json!([{"instType":"SWAP","instId":"BTC-USDT-SWAP","algoId":"90071992547409953",
                "ordType":"oco","side":"sell","posSide":"long","state":"live","closeFraction":"1",
                "slTriggerPx":"63124.5","slTriggerPxType":"mark","slOrdPx":"-1",
                "tpTriggerPx":"68345.6","tpTriggerPxType":"last","tpOrdPx":"-1","cTime":"1796610000000"}])
        } else if path.contains("ordType=trigger") {
            json!([{"instType":"SWAP","instId":"BTC-USDT-SWAP","algoId":"90071992547409955",
            "ordType":"trigger","side":"sell","posSide":"short","state":"live","sz":"2",
            "triggerPx":"64758.3","triggerPxType":"index","ordPx":"-1","cTime":"1796609998000",
            "attachAlgoOrds":[{
                "tpTriggerPx":"62345.6","tpTriggerPxType":"last","tpOrdPx":"-1",
                "slTriggerPx":"66891.3","slTriggerPxType":"mark","slOrdPx":"-1"
            }]}])
        } else {
            json!([])
        };
        json!({"code":"0","data":rows})
    }
}
