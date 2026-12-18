use super::*;
use serde_json::json;

const BTC: &str = "BTC-USDT-SWAP";
const T: u64 = 1_797_586_200_000;

#[test]
fn approved_routes_only() {
    assert!(main_only("main").is_ok());
    assert!(main_only("widget").is_err());
    assert!(contract(MarketKey::Spot(
        crypto_coin_tool::store::Exchange::Okx,
        "BTC-USDT"
    ))
    .is_err());
    for key in [MarketKey::OkxLast(BTC), MarketKey::OkxMark(BTC)] {
        assert_eq!(contract(key).unwrap(), BTC);
    }
    for p in ["1m", "1w", "1h", "5m&ccy=BTC"] {
        assert!(Query::new(Kind::Ratio, Some(p), None, None, T).is_err());
    }
    for n in [0, 1201] {
        assert!(Query::new(Kind::Marks, None, Some(n), None, T).is_err());
    }
    assert!(Query::new(Kind::Marks, Some("1H"), None, None, T).is_err());
}

#[test]
fn rest_cancel_is_independent_of_stream_revision() {
    let (_cancel, rx) = watch::channel(());
    let mut session = Session::new(rx);
    assert!(session.set_stream(3, true));
    session.cancel_requests(6);
    session.cancel_requests(2);
    assert_eq!(*session.cancelled.borrow(), Some(6));
    assert_eq!(session.stream_revision, Some(3));
    assert!(!session.set_stream(4, false));
    assert!(!session.set_stream(3, true));
    assert!(session.set_stream(5, true));
}

#[test]
fn oi_sample_timestamps_are_bucket_ends() {
    let q = Query::new(Kind::OiHistory, None, None, None, T + 157_077).unwrap();
    let mut out = std::collections::BTreeMap::new();
    let page = json!([
        ["1797586200000", "3193511", "31935", "1425302692"],
        ["1797585600000", "3190526.09000001049", "", "NaN"],
        ["1797585900000", "3193451.78", "31934.5178", "1425081050"],
        ["1797585900000", "3193451.78", "31934.5178", "1425081050"]
    ]);
    let next = q.merge(
        BTC,
        page.as_array().unwrap().clone(),
        q.initial_cursor(),
        &mut out,
    );
    assert_eq!(next.unwrap(), Some(T - 600_000));
    assert_eq!(out.len(), 2);
    assert_eq!(out[&(T - 300_000)]["oiUsd"], Value::Null);
    assert_eq!(out[&(T - 300_000)]["oiCcy"], Value::Null);
    assert_eq!(
        out[&T],
        json!({"ts":T,"oi":3193451.78,"oiCcy":31934.5178,"oiUsd":1425081050.})
    );
    let conflict = vec![json!(["1797585900000", "42", "1", "11"])];
    assert!(q
        .merge(BTC, conflict, q.initial_cursor(), &mut out)
        .is_err());
}

#[tokio::test]
async fn chart_owner_and_live_catalog_are_both_required() {
    use crypto_coin_tool::{store::Exchange, watchlist::demo_catalog_for};
    let market = Market::new(true).unwrap();
    let mut pairs = demo_catalog_for(Exchange::Binance);
    pairs.extend(demo_catalog_for(Exchange::Okx));
    market.set_pairs(&pairs);
    for owner in ["BTCUSDT", "BTC-USDT"] {
        for key in ["okx:last:BTC-USDT-SWAP", "okx:mark:BTC-USDT-SWAP"] {
            let chart = market.chart_key(owner, key).unwrap();
            assert_eq!(contract(chart).unwrap(), BTC);
            market.verify_chart(chart).await.unwrap();
        }
        assert!(contract(market.chart_key(owner, owner).unwrap()).is_err());
        for foreign in [
            "okx:last:ETH-USDT-SWAP",
            "okx:mark:1000BTC-USDT-SWAP",
            "okx:mark:BTC-USD-SWAP",
            "okx:trades:BTC-USDT-SWAP",
            "https://okx.com",
        ] {
            assert!(market.chart_key(owner, foreign).is_err());
        }
    }
    assert!(market
        .verify_chart(MarketKey::OkxLast("XYZ-USDT-SWAP"))
        .await
        .is_err());
    market.set_pairs(&[]);
    assert!(market
        .chart_key("BTC-USDT", "okx:mark:BTC-USDT-SWAP")
        .is_err());
}

#[test]
fn two_pages_skip_overlap_unconfirmed_and_non_mark_frames() {
    let q = Query::new(Kind::Marks, None, Some(3), Some(T), T + 300_000).unwrap();
    let mut out = std::collections::BTreeMap::new();
    let page = vec![
        json!(["1797586200000", "100", "105", "99", "102", "1"]),
        json!(["1797585900000", "100", "105", "99", "102", "0"]),
        json!(["1797585600000", "100", "105", "99", "102", "1"]),
    ];
    let cursor = q
        .merge(BTC, page, q.initial_cursor(), &mut out)
        .unwrap()
        .unwrap();
    assert_eq!(cursor, T - 600_000);
    let page = vec![
        json!(["1797585600000", "101", "105", "99", "102", "1"]),
        json!([
            "1797585300000",
            "100",
            "105",
            "99",
            "102",
            "123",
            "321",
            "432",
            "1"
        ]),
        json!(["1797585000000", "100", "105", "99", "102", "1"]),
    ];
    let cursor = q.merge(BTC, page, cursor, &mut out).unwrap().unwrap();
    assert_eq!(cursor, T - 1_200_000);
    assert_eq!(out.len(), 2);
    assert_eq!(
        out[&(T - 300_000)],
        json!({"ts":T-300_000,"open":100.,"high":105.,"low":99.,"close":102.})
    );
    assert_eq!(q.merge(BTC, vec![], cursor, &mut out).unwrap(), None);
    assert_eq!(
        q.merge(BTC, vec![json!(["1797585000000"])], cursor, &mut out)
            .unwrap(),
        None
    );
}

#[test]
fn snapshots_match_product_and_missing_units_are_never_inferred() {
    let raw = json!({"instType":"SWAP","instId":BTC,"ts":T.to_string(),"oi":"0","oiUsd":"-30"});
    assert_eq!(decode::cursor(Kind::Oi, &raw, "ETH-USDT-SWAP"), None);
    let ts = decode::cursor(Kind::Oi, &raw, BTC).unwrap();
    assert_eq!(
        decode::sample(Kind::Oi, &raw, ts, 300_000).unwrap().1,
        json!({"ts":T,"oi":0.,"oiUsd":null,"oiCcy":null})
    );
    for invalid in ["", "NaN", "-1", "inf"] {
        let raw = json!(["1797585900000", invalid]);
        assert_eq!(
            decode::sample(Kind::Ratio, &raw, T - 300_000, 300_000)
                .unwrap()
                .1["ratio"],
            Value::Null
        );
    }
    for (period, step) in [
        ("5m", 300_000),
        ("15m", 900_000),
        ("30m", 1_800_000),
        ("1H", 3_600_000),
        ("4H", 14_400_000),
    ] {
        let q = Query::new(Kind::Ratio, Some(period), None, None, T).unwrap();
        let end = T - T % step;
        let raw = json!([(end - step).to_string(), "1.5"]);
        assert_eq!(
            decode::sample(q.kind, &raw, end - step, q.step).unwrap().1,
            json!({"ts":end,"ratio":1.5})
        );
        assert!(decode::sample(q.kind, &raw, end - 1, q.step).is_none());
    }
}

#[test]
fn funding_uses_exchange_settlement_times_and_only_realized_history() {
    let mut raw = json!({"instType":"SWAP","instId":BTC,"ts":(T-500).to_string(),
        "fundingRate":"0.0001","settState":"processing","fundingTime":T.to_string(),
        "nextFundingTime":(T+14_400_000).to_string(),"settFundingRate":"-0.00002"});
    let current = decode::sample(Kind::Funding, &raw, T - 500, 1).unwrap().1;
    assert_eq!(current["fundingRate"], 0.0001);
    assert_eq!(current["nextFundingTime"], T + 14_400_000);
    assert_eq!(current["settState"], "processing");
    let q = Query::new(Kind::FundingHistory, None, None, Some(T), T + 100).unwrap();
    assert_eq!(q.initial_cursor(), T + 1);
    assert_eq!(decode::cursor(q.kind, &raw, BTC), Some(T));
    assert_eq!(
        decode::sample(q.kind, &raw, T, 1).unwrap().1["realizedRate"],
        Value::Null
    );
    for v in [0., -0.00003, 0.00002] {
        raw["realizedRate"] = json!(v.to_string());
        assert_eq!(
            decode::sample(q.kind, &raw, T, 1).unwrap().1["realizedRate"],
            v
        );
    }
}

#[test]
fn all_and_only_valid_liquidation_details_for_the_exact_instrument() {
    let entry = |pos: &str, side: &str| json!({"posSide":pos,"side":side,"bkPx":"0.004453","sz":"12.5","ts":"1797569232698"});
    let long = entry("long", "sell");
    let mut details = vec![
        long.clone(),
        entry("short", "buy"),
        entry("net", "sell"),
        entry("long", "buy"),
        entry("short", "sell"),
    ];
    for (key, bad) in [
        ("sz", "-2"),
        ("sz", "0"),
        ("sz", "1e999"),
        ("ts", "13"),
        ("ts", ""),
        ("bkPx", "0"),
        ("bkPx", "NaN"),
    ] {
        let mut row = long.clone();
        row[key] = json!(bad);
        details.push(row);
    }
    let mut frame = json!({"arg":{"channel":"liquidation-orders","instType":"SWAP"},
        "data":[{"instType":"SWAP","instId":BTC,"details":details},
            {"instType":"SWAP","instId":"ETH-USDT-SWAP","details":[long]},
            {"instType":"FUTURES","instId":BTC,"details":[long]},
            {"instType":"SWAP","instId":BTC,"details":[long]}]});
    let rows = decode::liquidations(&frame, BTC);
    assert_eq!(rows.len(), 6);
    assert_eq!(
        rows[0],
        json!({"side":"long","price":0.004453,"size":12.5,"ts":1797569232698u64})
    );
    assert_eq!(rows[0], rows[5]);
    assert_eq!(rows[1]["side"], "short");
    assert!(rows[2..5].iter().all(|r| r["side"] == "unknown"));
    let hash = stream::fingerprint(BTC, &rows);
    assert_eq!(
        hash,
        stream::fingerprint(BTC, &decode::liquidations(&frame, BTC))
    );
    assert_ne!(hash, stream::fingerprint(BTC, &rows[1..]));
    frame["arg"]["instType"] = json!("FUTURES");
    assert!(decode::liquidations(&frame, BTC).is_empty());
    assert!(decode::liquidations(&json!({}), BTC).is_empty());
}

#[test]
fn retry_after_parses_seconds_and_falls_back_safely() {
    use reqwest::header::{HeaderMap, RETRY_AFTER};
    let mut headers = HeaderMap::new();
    headers.insert(RETRY_AFTER, "37".parse().unwrap());
    assert_eq!(rest::retry_after(&headers).as_secs(), 37);
    headers.insert(RETRY_AFTER, "invalid".parse().unwrap());
    assert_eq!(rest::retry_after(&headers).as_secs(), 2);
}

#[cfg(debug_assertions)]
#[test]
fn demo_heat_inputs_align_over_48_hours_plus_warmup() {
    let samples = |kind| {
        demo::history(
            BTC,
            &Query::new(kind, None, Some(1153), None, T + 1).unwrap(),
            T + 1,
        )
    };
    let oi = samples(Kind::OiHistory);
    let marks = samples(Kind::Marks);
    assert_eq!(marks.len(), 1153);
    assert_eq!(oi[0]["ts"], T - 96 * 3_600_000);
    assert_eq!(oi.last().unwrap()["ts"], T);
    assert!(oi
        .iter()
        .zip(marks)
        .all(|(o, m)| o["ts"] == m["ts"] && m.get("volume").is_none()));
}

#[tokio::test]
#[ignore = "requires OKX public endpoints"]
async fn smoke_rest() {
    let client = rest::Rest::default();
    let now = now_ms();
    for (kind, count, field) in [
        (Kind::Oi, 1, "oi"),
        (Kind::Funding, 1, "fundingRate"),
        (Kind::FundingHistory, 10, "realizedRate"),
        (Kind::Ratio, 101, "ratio"),
        (Kind::OiHistory, 1153, "oi"),
        (Kind::Marks, 1153, "close"),
    ] {
        let query = Query::new(kind, None, Some(count), None, now).unwrap();
        let data = client.fetch(&query, BTC).await.unwrap();
        eprintln!("{kind:?} {} rows; latest {:?}", data.len(), data.last());
        assert_eq!(data.len(), count, "{kind:?} page size");
        assert!(
            data.iter().all(|r| r[field].is_number()),
            "{kind:?} invalid units"
        );
        if matches!(kind, Kind::Oi | Kind::OiHistory) {
            assert!(data
                .iter()
                .all(|r| r["oiUsd"].is_number() && r["oiCcy"].is_number()));
        }
        if matches!(kind, Kind::OiHistory | Kind::Marks | Kind::Ratio) {
            let last = data.last().unwrap()["ts"].as_u64().unwrap();
            assert!(last <= query.cutoff && query.cutoff - last < 600_000);
            assert!(
                data.windows(2).all(|pair| {
                    pair[0]["ts"].as_u64().unwrap() + 300_000 == pair[1]["ts"].as_u64().unwrap()
                }),
                "{kind:?} gap"
            );
        }
    }
}

#[tokio::test]
#[ignore = "requires OKX public endpoints"]
async fn smoke_stream() {
    let mut socket = stream::subscribe().await.unwrap();
    eprintln!("OKX confirmed the SWAP liquidation-orders subscription");
    let event = tokio::time::timeout(std::time::Duration::from_secs(12), async {
        if let Some(text) = crypto_coin_tool::okx::next_text(&mut socket).await {
            let frame = serde_json::from_str::<Value>(&text).unwrap();
            let id = frame["data"][0]["instId"].as_str().unwrap();
            let rows = decode::liquidations(&frame, id);
            assert!(!rows.is_empty(), "no normalized details in {frame}");
            return (id.to_owned(), rows);
        }
        panic!("unexpected socket close")
    })
    .await;
    match event {
        Ok((id, rows)) => eprintln!("{id}: {} details; first {}", rows.len(), rows[0]),
        Err(_) => eprintln!("No SWAP event observed for 12 seconds. Only ACK verified."),
    }
}
