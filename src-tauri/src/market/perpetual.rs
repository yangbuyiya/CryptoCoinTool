use super::{backoff, now_ms, Market, Quote, SNAPSHOT_INTERVAL};
use crate::okx::perpetual::{self, parse_key, Basis};
use std::{collections::HashMap, sync::Mutex};
use tokio::time::sleep;

impl Market {
    /// 永续订阅只取决于启用的提醒，与现货自选、账户连接及窗口状态无关。
    pub fn set_perpetuals(&self, mut keys: Vec<String>) {
        keys.retain(|key| parse_key(key).is_some());
        keys.sort_unstable();
        keys.dedup();
        let mut quotes = self.perpetual_quotes.lock().unwrap();
        self.perpetuals.send_if_modified(|current| {
            if current.symbols == keys {
                return false;
            }
            // 演示模式允许在保存第一条规则前注入独立的预览价。
            if !self.demo {
                quotes.retain(|key, _| keys.binary_search(key).is_ok());
            }
            current.revision += 1;
            current.symbols = keys;
            true
        });
    }

    /// 编辑预览和保存复核不改变订阅，不把临时 REST 结果写入提醒缓存。
    pub async fn perpetual_snapshot(&self, key: &str) -> Result<Quote, String> {
        let (basis, id) = parse_key(key).ok_or("无效的 OKX USDT 永续行情代码")?;
        let cached = || self.quote(key).filter(|q| q.fresh_at(now_ms()));
        if let Some(quote) = cached() {
            return Ok(quote);
        }
        if self.demo {
            return Err("暂无有效的 OKX 永续模拟行情".into());
        }
        let result = perpetual::snapshots(&self.http, basis, &[id]).await;
        // 等待网络期间可能收到同一合约、同一价格类型的更新推送。
        if let Some(quote) = cached() {
            return Ok(quote);
        }
        result?
            .into_iter()
            .find(|q| q.symbol == key && q.fresh_at(now_ms()))
            .ok_or_else(|| format!("{id} 暂无有效的 OKX 永续行情"))
    }

    fn accept_perpetual(&self, revision: u64, quote: &Quote) -> Option<bool> {
        let mut quotes = self.perpetual_quotes.lock().unwrap();
        Self::accept_subscribed(&mut quotes, &self.perpetuals, revision, quote)
    }

    pub(super) async fn run_perpetuals(&self, on_quote: &(impl Fn(&Quote, bool) + Sync)) {
        let mut subscriptions = self.perpetuals.subscribe();
        loop {
            let active = subscriptions.borrow_and_update().clone();
            let deliver = |quote: Quote| {
                if let Some(recovered) = self.accept_perpetual(active.revision, &quote) {
                    on_quote(&quote, recovered);
                }
            };
            tokio::select! {
                biased;
                result = subscriptions.changed() => if result.is_err() { return; },
                _ = self.watch_perpetuals(&active.symbols, &deliver), if !active.symbols.is_empty() => {},
            }
        }
    }

    async fn watch_perpetuals(&self, keys: &[String], deliver: &(impl Fn(Quote) + Sync)) {
        // 仅记录 WS 活跃时间。某一路断流时，其他推送和补回的 REST 价格
        // 都不应中止这一路每 5 秒一次的回退请求。
        let streaming = &Mutex::new(HashMap::new());
        let stream_loop = async {
            let mut failures = 0;
            loop {
                perpetual::stream(keys, |quote| {
                    if !quote.fresh_at(now_ms()) {
                        return;
                    }
                    streaming
                        .lock()
                        .unwrap()
                        .insert(quote.symbol.clone(), quote.time_ms);
                    failures = 0;
                    deliver(quote);
                })
                .await;
                streaming.lock().unwrap().clear();
                sleep(backoff(failures)).await;
                failures = failures.saturating_add(1);
            }
        };
        let fallback = |basis| async move {
            let mut failures = 0;
            loop {
                let ids = fallback_ids(keys, basis, &streaming.lock().unwrap());
                if !ids.is_empty() {
                    match perpetual::snapshots(&self.http, basis, &ids).await {
                        Ok(quotes) if !quotes.is_empty() => {
                            failures = 0;
                            quotes.into_iter().for_each(deliver);
                        }
                        _ => {
                            sleep(SNAPSHOT_INTERVAL.max(backoff(failures))).await;
                            failures = failures.saturating_add(1);
                            continue;
                        }
                    }
                }
                sleep(SNAPSHOT_INTERVAL).await;
            }
        };
        tokio::join!(stream_loop, fallback(Basis::Mark), fallback(Basis::Last));
    }
}

fn fallback_ids<'a>(
    keys: &'a [String],
    basis: Basis,
    streaming: &HashMap<String, u64>,
) -> Vec<&'a str> {
    let now = now_ms();
    keys.iter()
        .filter_map(|key| {
            let (source, id) = parse_key(key)?;
            let recent = streaming
                .get(key)
                .is_some_and(|ts| now.saturating_sub(*ts) < 15_000);
            (source == basis && !recent).then_some(id)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::MAX_QUOTE_AGE_MS;
    use crate::store::{Exchange, Pair};

    const MARK: &str = "okx:mark:BTC-USDT-SWAP";
    const LAST: &str = "okx:last:BTC-USDT-SWAP";

    #[test]
    fn subscriptions_deduplicate_reject_late_frames_and_prune_only_removed_keys() {
        let market = Market::new(false).unwrap();
        let keys = vec![LAST.to_owned(), MARK.to_owned()];
        market.set_perpetuals(vec![
            MARK.into(),
            LAST.into(),
            LAST.into(),
            "BTCUSDT".into(),
        ]);
        market.set_perpetuals(keys.clone());
        assert_eq!(market.perpetuals.borrow().symbols, keys);
        assert_eq!(market.perpetuals.borrow().revision, 1);
        let tick = |key: &str, ts| Quote::from_prices(key.into(), "100", "", ts).unwrap();
        let now = now_ms();
        for stale in [now - MAX_QUOTE_AGE_MS - 1, now + 60_000] {
            assert_eq!(market.accept_perpetual(1, &tick(MARK, stale)), None);
        }
        assert_eq!(market.accept_perpetual(1, &tick("BTC-USDT", now)), None);
        assert_eq!(market.accept_perpetual(1, &tick(MARK, now)), Some(false));
        for late in [now, now - 1] {
            assert_eq!(market.accept_perpetual(1, &tick(MARK, late)), None);
        }
        let streaming = HashMap::from([(MARK.to_owned(), now), (LAST.to_owned(), now - 20_000)]);
        assert!(fallback_ids(&keys, Basis::Mark, &streaming).is_empty());
        assert_eq!(
            fallback_ids(&keys, Basis::Last, &streaming),
            ["BTC-USDT-SWAP"]
        );
        assert_eq!(
            fallback_ids(&keys, Basis::Mark, &HashMap::new()),
            ["BTC-USDT-SWAP"]
        );
        assert_eq!(market.accept_perpetual(1, &tick(LAST, now)), Some(false));
        market.set_perpetuals(vec![LAST.into()]);
        assert!(market.quote(MARK).is_none());
        assert!(market.quote(LAST).is_some());
        assert_eq!(market.accept_perpetual(1, &tick(LAST, now + 1)), None);
        market.retry();
        assert_eq!(market.accept_perpetual(2, &tick(LAST, now + 1)), None);
        assert_eq!(
            market.accept_perpetual(3, &tick(LAST, now + 1)),
            Some(false)
        );
        market.set_perpetuals(vec![]);
        assert!(market.quote(LAST).is_none());
        assert!(market.quotes().is_empty());
        assert!(market.spark(MARK).is_none());
    }

    #[tokio::test]
    async fn demo_preview_needs_no_subscription_and_cannot_fall_back_to_spot_or_another_basis() {
        let market = Market::new(true).unwrap();
        market.set_pairs(&[Pair {
            exchange: Exchange::Okx,
            symbol: "BTC-USDT".into(),
            base: "BTC".into(),
            quote: "USDT".into(),
        }]);
        market
            .demo_update("BTC-USDT", 100.into(), None, false)
            .unwrap();
        assert!(market.perpetual_snapshot(MARK).await.is_err());
        assert!(market.demo_update(MARK, 0.into(), None, false).is_err());
        assert!(market
            .demo_update("okx:mark:BTC-USDT", 101.into(), None, false)
            .is_err());
        market.demo_update(MARK, 101.into(), None, false).unwrap();
        assert_eq!(
            market.perpetual_snapshot(MARK).await.unwrap().price,
            101.into()
        );
        assert!(market.perpetual_snapshot(LAST).await.is_err());
        market.demo_update(LAST, 99.into(), None, true).unwrap();
        assert!(market.perpetual_snapshot(LAST).await.is_err());
        market.set_perpetuals(vec![MARK.into(), LAST.into()]);
        let (_, recovered) = market.demo_update(LAST, 98.into(), None, false).unwrap();
        assert!(recovered);
        assert_eq!(
            market.perpetual_snapshot(LAST).await.unwrap().price,
            98.into()
        );
        assert_eq!(market.quote(MARK).unwrap().price, 101.into());
        assert_eq!(market.quotes().len(), 1);
        assert_eq!(market.spark("BTC-USDT").unwrap(), vec![100.]);
        assert!(market.spark(MARK).is_none());
        market.run(|_, _| panic!("演示模式不应联网推送")).await;
    }

    #[tokio::test]
    #[ignore = "OKX public SWAP market subscription lifecycle"]
    async fn live_okx_swap_changes_subscriptions_without_spot_pairs() {
        let market = Market::new(false).unwrap();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        market.set_perpetuals(vec![MARK.into()]);
        tokio::select! {
            _ = market.run(|q, _| {
                assert_eq!(market.quote(&q.symbol).as_ref(), Some(q));
                tx.send(q.clone()).unwrap();
            }) => panic!("永续行情提前结束"),
            _ = sleep(std::time::Duration::from_secs(25)) => panic!("切换订阅超时"),
            _ = async {
                for key in [MARK, LAST] {
                    market.set_perpetuals(vec![key.into()]);
                    let received = loop {
                        let quote = rx.recv().await.unwrap();
                        if quote.symbol == key {
                            break quote;
                        }
                    };
                    assert!(received.fresh_at(now_ms()));
                    assert!(market.perpetual_snapshot(key).await.unwrap().time_ms >= received.time_ms);
                }
                market.set_perpetuals(vec![]);
                assert!(market.quote(MARK).is_none() && market.quote(LAST).is_none());
                assert!(market.quotes().is_empty());
            } => {}
        }
    }
}
