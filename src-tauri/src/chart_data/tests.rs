use super::*;
use crate::{candles::decode_okx_candle, market::Market, watchlist::demo_catalog_for};
use serde_json::Value;
use std::collections::BTreeMap;

const MARK: &str = "okx:mark:BTC-USDT-SWAP";
const LAST: &str = "okx:last:BTC-USDT-SWAP";

#[tokio::test]
#[ignore = "OKX public REST"]
async fn live_swap_ohlc_and_previous_page() {
    let market = Market::new(false).unwrap();
    market.set_pairs(&demo_catalog_for(Exchange::Binance));
    for key in [MARK, LAST] {
        let page = market
            .chart_history("BTCUSDT", key, None, Interval::Hour, None)
            .await
            .unwrap();
        assert_eq!(page.symbol, key);
        assert_eq!(page.candles.len(), 800);
        assert!(page
            .candles
            .iter()
            .all(|c| c.volume.is_none() == (key == MARK)));
        let cursor = page.candles[0].time * 1000;
        let old = market
            .chart_history("BTCUSDT", key, None, Interval::Hour, Some(cursor))
            .await
            .unwrap();
        assert_eq!(old.closed_at_ms, cursor);
        assert_eq!(old.candles.len(), 800);
        assert!(old
            .candles
            .iter()
            .all(|c| c.volume.is_none() == (key == MARK)));
    }
}

#[test]
fn both_spot_owners_share_only_the_validated_swap_keys() {
    let binance = &demo_catalog_for(Exchange::Binance)[0];
    let okx = &demo_catalog_for(Exchange::Okx)[0];
    let decode = |pair: &Pair, s: &'static str| MarketKey::for_pair(pair, s);
    assert_ne!(
        decode(binance, "BTCUSDT").unwrap(),
        decode(okx, "BTC-USDT").unwrap()
    );
    assert_eq!(decode(binance, MARK), decode(okx, MARK));
    assert_ne!(decode(okx, MARK), decode(okx, LAST));
    for s in [
        "BTC-USDT",
        "BTC-USDT-SWAP",
        "okx:mark:1000BTC-USDT-SWAP",
        "okx:mark:ETH-USDT-SWAP",
        "okx:last:BTC-USD-SWAP",
        "okx:candle:BTC-USDT-SWAP",
        "https://example.com",
    ] {
        assert!(decode(binance, s).is_err());
    }
    let mut invalid = binance.clone();
    invalid.base = "ETH".into();
    assert!(decode(&invalid, MARK).is_err());
}

#[test]
fn six_column_mark_is_unambiguous_sorted_and_deduplicated() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../scripts/fixtures/chart-okx-swap.json"
    ))
    .unwrap();
    let mut page: Vec<Vec<Value>> =
        serde_json::from_value(fixture["mark"]["data"].clone()).unwrap();
    let trade = fixture["last"]["data"][1].as_array().unwrap();
    let h = Interval::Hour;
    let mut bars = BTreeMap::new();
    let append = |bars: &mut BTreeMap<_, _>, rows: &[Vec<Value>]| {
        history::MARK.append(bars, rows, h, 3_600_000, 14_400_000)
    };
    page.push(page[1].clone());
    page.reverse();
    assert_eq!(append(&mut bars, &page).unwrap(), 3_600_000);
    assert_eq!(bars.len(), 2);
    assert_eq!(bars[&7_200_000].close, 11.2);
    assert!(bars.values().all(|bar| bar.volume.is_none()));
    assert!(serde_json::to_value(&bars[&7_200_000]).unwrap()["volume"].is_null());
    page[0][4] = "10.3".into();
    assert!(append(&mut bars, &page).is_err());
    assert!(decode_mark(trade, h).is_err());
    assert_eq!(decode_okx_candle(trade, h).unwrap().0.volume, 300.);
    assert!(decode_okx_candle(&page[0], h).is_err());
    for (i, value) in [
        (0, "1"),
        (1, "0"),
        (2, "NaN"),
        (3, "90"),
        (4, "-1"),
        (5, "bad"),
    ] {
        let mut row = page[0].clone();
        row[i] = value.into();
        assert!(decode_mark(&row, h).is_err());
    }
}

#[tokio::test]
async fn swap_history_paging_and_owner_removal_do_not_mutate_spot() {
    let market = Market::new(true).unwrap();
    let binance = demo_catalog_for(Exchange::Binance)[0].clone();
    let okx = demo_catalog_for(Exchange::Okx)[0].clone();
    market.set_pairs(&[binance.clone(), okx.clone()]);
    let h = Interval::Hour;
    let history = |owner, symbol, before| market.chart_history(owner, symbol, None, h, before);
    let marks = history("BTCUSDT", MARK, None).await.unwrap();
    assert_eq!(marks.symbol, MARK);
    assert_eq!(marks.candles.len(), 800);
    assert!(marks.candles.iter().all(|c| c.volume.is_none()));
    let cursor = marks.candles[0].time * 1000;
    let older = history("BTC-USDT", MARK, Some(cursor)).await.unwrap();
    assert_eq!(older.closed_at_ms, cursor);
    assert_eq!(
        h.shift(older.candles.last().unwrap().time * 1000, 1),
        Some(cursor)
    );
    let last = history("BTCUSDT", LAST, None).await.unwrap();
    assert!(last.candles[0].volume.is_some());
    assert_ne!(last.candles[0].close, marks.candles[0].close);
    assert_ne!(
        last.candles[0].close,
        history("BTCUSDT", "BTCUSDT", None).await.unwrap().candles[0].close
    );
    assert!(history("ETHUSDT", LAST, None).await.is_err());
    assert!(history("BTCUSDT", MARK, Some(1234)).await.is_err());
    assert!(market
        .chart_history("BTCUSDT", MARK, Some(cursor), h, Some(cursor))
        .await
        .is_err());
    let unknown = Pair {
        symbol: "NOCONTRACTUSDT".into(),
        base: "NOCONTRACT".into(),
        ..binance
    };
    market.set_pairs(&[okx, unknown]);
    assert!(history("BTCUSDT", MARK, None).await.is_err());
    assert!(history("BTC-USDT", MARK, None).await.is_ok());
    assert!(
        history("NOCONTRACTUSDT", "okx:mark:NOCONTRACT-USDT-SWAP", None)
            .await
            .is_err()
    );
    assert!(market.quotes().is_empty());
}

#[test]
fn all_utc_intervals_share_closed_and_stream_shapes() {
    let cases: Vec<(Interval, String, String, String)> =
        serde_json::from_str(include_str!("../../../scripts/fixtures/chart-utc.json")).unwrap();
    for (interval, _, at, _) in cases {
        let stamp = at
            .parse::<chrono::DateTime<chrono::Utc>>()
            .unwrap()
            .timestamp_millis();
        let data = serde_json::json!([stamp.to_string(), "10", "12", "8", "11", "1"]);
        let (bar, closed) = decode_mark(data.as_array().unwrap(), interval).unwrap();
        assert!(closed);
        assert_eq!(bar.time, stamp as u64 / 1000);
        assert_eq!(
            MarketKey::OkxMark("id").channel(interval),
            format!("mark-price-candle{}", interval.okx_bar())
        );
        assert_eq!(
            MarketKey::OkxLast("id").channel(interval),
            format!("candle{}", interval.okx_bar())
        );
    }
}
