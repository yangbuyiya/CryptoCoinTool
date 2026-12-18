use super::MarketKey;
use crate::okx;
use serde::Deserialize;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Contract {
    inst_type: String,
    inst_id: String,
    state: String,
    uly: String,
    settle_ccy: String,
    ct_type: String,
    ct_val_ccy: String,
}

impl Contract {
    fn matches(&self, id: &str) -> bool {
        self.inst_id == id
            && self.inst_type == "SWAP"
            && self.state == "live"
            && self.ct_type == "linear"
            && self.settle_ccy == "USDT"
            && id.strip_suffix("-SWAP") == Some(self.uly.as_str())
            && self.uly.strip_suffix("-USDT") == Some(self.ct_val_ccy.as_str())
    }
}

// One public catalog, shared by simultaneous snapshot and stream startup.
#[derive(Default)]
pub(crate) struct Catalog(Mutex<Option<(Instant, Vec<Contract>)>>);

impl Catalog {
    pub(crate) async fn validate(
        &self,
        client: &reqwest::Client,
        key: MarketKey<'_>,
        demo: bool,
    ) -> Result<(), String> {
        let (MarketKey::OkxMark(id) | MarketKey::OkxLast(id)) = key else {
            return Ok(());
        };
        let found = if demo {
            matches!(
                id,
                "BTC-USDT-SWAP"
                    | "ETH-USDT-SWAP"
                    | "SOL-USDT-SWAP"
                    | "DOGE-USDT-SWAP"
                    | "SHIB-USDT-SWAP"
            )
        } else {
            let mut cache = self.0.lock().await;
            if cache
                .as_ref()
                .is_none_or(|(at, _)| at.elapsed() >= Duration::from_secs(60))
            {
                let rows = okx::get(client, "/public/instruments", &[("instType", "SWAP")]).await?;
                *cache = Some((Instant::now(), rows));
            }
            cache
                .as_ref()
                .is_some_and(|(_, rows)| rows.iter().any(|row| row.matches(id)))
        };
        if !found {
            return Err(format!("OKX 暂无同单位的有效合约 {id}，可切回现货"));
        }
        Ok(())
    }
}

#[test]
fn catalog_requires_live_linear_same_base_and_settlement() {
    let valid = serde_json::json!({
        "instType":"SWAP","instId":"BTC-USDT-SWAP","state":"live","uly":"BTC-USDT",
        "settleCcy":"USDT","ctType":"linear","ctValCcy":"BTC"
    });
    let check = |row| {
        serde_json::from_value::<Contract>(row)
            .unwrap()
            .matches("BTC-USDT-SWAP")
    };
    assert!(check(valid.clone()));
    for (field, value) in [
        ("instType", "FUTURES"),
        ("instId", "BTC-USD-SWAP"),
        ("state", "suspend"),
        ("uly", "1000BTC-USDT"),
        ("settleCcy", "USDC"),
        ("ctType", "inverse"),
        ("ctValCcy", "1000BTC"),
    ] {
        let mut row = valid.clone();
        row[field] = value.into();
        assert!(!check(row), "{field}");
    }
}
