//! 同一永续合约的标记价和最新成交价独立订阅，不能相互替代。
use super::{connect, get, next_text, Frame, PUBLIC_WS};
use crate::market::Quote;
use futures_util::SinkExt;
use serde::Deserialize;
use serde_json::json;
use std::time::Duration;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Basis {
    Mark,
    Last,
}

pub(crate) fn parse_key(key: &str) -> Option<(Basis, &str)> {
    let (prefix, id) = key.rsplit_once(':')?;
    let basis = match prefix {
        "okx:mark" => Basis::Mark,
        "okx:last" => Basis::Last,
        _ => return None,
    };
    let base = id.strip_suffix("-USDT-SWAP")?;
    (!base.is_empty() && base.len() <= 64 && base.chars().all(char::is_alphanumeric))
        .then_some((basis, id))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Price {
    inst_type: String,
    inst_id: String,
    #[serde(default)]
    mark_px: String,
    #[serde(default)]
    last: String,
    ts: String,
}

impl Price {
    fn quote(self, basis: Basis) -> Option<Quote> {
        if self.inst_type != "SWAP" {
            return None;
        }
        let (prefix, price) = match basis {
            Basis::Mark => ("okx:mark", self.mark_px),
            Basis::Last => ("okx:last", self.last),
        };
        let key = format!("{prefix}:{}", self.inst_id);
        parse_key(&key)?;
        Quote::from_prices(key, &price, "", self.ts.parse().ok()?)
    }
}

/// ids 按合约代码排序。编辑时请求单合约，断流时同类行情最多一次批量请求。
pub(crate) async fn snapshots(
    client: &reqwest::Client,
    basis: Basis,
    ids: &[&str],
) -> Result<Vec<Quote>, String> {
    let rows: Vec<Price> = match (basis, ids) {
        (_, []) => return Ok(vec![]),
        (Basis::Mark, [id]) => {
            get(
                client,
                "/public/mark-price",
                &[("instType", "SWAP"), ("instId", id)],
            )
            .await?
        }
        (Basis::Mark, _) => get(client, "/public/mark-price", &[("instType", "SWAP")]).await?,
        (Basis::Last, [id]) => get(client, "/market/ticker", &[("instId", id)]).await?,
        (Basis::Last, _) => get(client, "/market/tickers", &[("instType", "SWAP")]).await?,
    };
    Ok(rows
        .into_iter()
        .filter(|row| ids.binary_search(&row.inst_id.as_str()).is_ok())
        .filter_map(|row| row.quote(basis))
        .collect())
}

fn decode(frame: &str) -> Option<Quote> {
    let frame: Frame<Price> = serde_json::from_str(frame).ok()?;
    let basis = match frame.arg.channel.as_str() {
        "mark-price" => Basis::Mark,
        "tickers" => Basis::Last,
        _ => return None,
    };
    frame
        .data
        .into_iter()
        .find(|row| row.inst_id == frame.arg.inst_id)?
        .quote(basis)
}

pub(crate) async fn stream(keys: &[String], mut deliver: impl FnMut(Quote) + Send) {
    let Ok(mut socket) = connect(PUBLIC_WS).await else {
        return;
    };
    for chunk in keys.chunks(128) {
        let args: Vec<_> = chunk
            .iter()
            .filter_map(|key| {
                let (basis, id) = parse_key(key)?;
                let channel = match basis {
                    Basis::Mark => "mark-price",
                    Basis::Last => "tickers",
                };
                Some(json!({"channel":channel, "instId":id}))
            })
            .collect();
        let request = json!({"op":"subscribe","args":args});
        let send = socket.send(Message::text(request.to_string()));
        if !matches!(timeout(Duration::from_secs(5), send).await, Ok(Ok(()))) {
            return;
        }
    }
    while let Ok(Some(frame)) = timeout(Duration::from_secs(45), next_text(&mut socket)).await {
        if let Some(quote) = decode(&frame).filter(|q| keys.binary_search(&q.symbol).is_ok()) {
            deliver(quote);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::{now_ms, Market};
    use std::collections::HashSet;

    #[test]
    fn swap_channels_require_matching_contract_and_price_field() {
        let mut frame = json!({
            "arg":{"channel":"mark-price","instId":"BTC-USDT-SWAP"},
            "data":[{"instType":"SWAP","instId":"BTC-USDT-SWAP","markPx":"97","last":"99","ts":"12345"}]
        });
        let mark = decode(&frame.to_string()).unwrap();
        assert_eq!(mark.symbol, "okx:mark:BTC-USDT-SWAP");
        assert_eq!(mark.price, 97.into());
        assert!(mark.change.is_none());
        frame["arg"]["channel"] = json!("tickers");
        let last = decode(&frame.to_string()).unwrap();
        assert_eq!(last.symbol, "okx:last:BTC-USDT-SWAP");
        assert_eq!(last.price, 99.into());
        assert_eq!(last.time_ms, 12345);
        for (field, value) in [
            ("instType", "SPOT"),
            ("instId", "ETH-USDT-SWAP"),
            ("ts", "bad"),
            ("last", "0"),
            ("last", ""),
        ] {
            let mut invalid = frame.clone();
            invalid["data"][0][field] = json!(value);
            assert!(decode(&invalid.to_string()).is_none());
        }
        frame["arg"]["channel"] = json!("index-tickers");
        assert!(decode(&frame.to_string()).is_none());
        frame["arg"]["channel"] = json!("mark-price");
        frame["data"][0]["markPx"] = json!("");
        assert!(decode(&frame.to_string()).is_none());
        for key in [
            "okx:mark:BTC-USDT",
            "okx:last:BTC-USD-SWAP",
            "okx:last:-USDT-SWAP",
            "okx:index:BTC-USDT-SWAP",
            "BTCUSDT",
        ] {
            assert!(parse_key(key).is_none());
        }
    }

    #[tokio::test]
    #[ignore = "OKX public SWAP REST and WebSocket"]
    async fn live_okx_swap_snapshots_and_stream() {
        let market = Market::new(false).unwrap();
        let keys = [
            "okx:last:BTC-USDT-SWAP".to_owned(),
            "okx:mark:BTC-USDT-SWAP".to_owned(),
        ];
        for key in &keys {
            let quote = market.perpetual_snapshot(key).await.unwrap();
            assert_eq!(&quote.symbol, key);
            assert!(quote.fresh_at(now_ms()));
            assert!(market.quote(key).is_none());
        }
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap();
        for source in [Basis::Mark, Basis::Last] {
            let quotes = snapshots(&client, source, &["BTC-USDT-SWAP", "ETH-USDT-SWAP"])
                .await
                .unwrap();
            assert_eq!(quotes.len(), 2);
            assert!(quotes.iter().all(|q| q.fresh_at(now_ms())));
        }
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Quote>();
        tokio::select! {
            _ = stream(&keys, |q| tx.send(q).unwrap()) => panic!("OKX 永续提前断流"),
            _ = tokio::time::sleep(Duration::from_secs(25)) => panic!("未收到两种永续价格"),
            _ = async {
                let mut received = HashSet::new();
                while received.len() < keys.len() {
                    let quote = rx.recv().await.unwrap();
                    assert!(keys.contains(&quote.symbol));
                    assert!(quote.fresh_at(now_ms()));
                    received.insert(quote.symbol);
                }
            } => {}
        }
    }
}
