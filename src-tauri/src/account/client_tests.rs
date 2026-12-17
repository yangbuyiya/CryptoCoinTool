use super::*;
use serde_json::json;
use std::sync::{atomic::AtomicUsize, Arc};

fn creds(site: &str) -> Credentials {
    Credentials {
        site: site.into(),
        api_key: "mock-key".into(),
        secret_key: "mock-secret".into(),
        passphrase: "mock-passphrase".into(),
    }
}

fn success(rows: impl Into<Value>) -> Value {
    json!({"code": "0", "data": rows.into()})
}

async fn verified(f: impl Fn(&str) -> Value + Send + Sync + 'static) -> Client {
    let client = Client::fixture(creds("global"), move |path| {
        if path == "/api/v5/account/config" {
            return success(json!([{"perm":"read_only"}]));
        }
        f(path)
    })
    .unwrap();
    assert_eq!(
        client.fetch(Page::Positions).await.unwrap_err(),
        ApiError::Permission
    );
    client.verify().await.unwrap();
    client
}

#[test]
fn fixed_https_origins_and_only_bodyless_get_requests() {
    for (site, host) in [
        ("global", "openapi.okx.com"),
        ("us", "us.okx.com"),
        ("eea", "eea.okx.com"),
    ] {
        let api = Client::new(creds(site)).unwrap();
        for (endpoint, path) in [
            (Endpoint::Time, "/api/v5/public/time"),
            (Endpoint::Config, "/api/v5/account/config"),
            (Endpoint::Positions(Product::Swap), "/api/v5/account/positions?instType=SWAP"),
            (Endpoint::Pending(Product::Futures, Book::Ordinary, None), "/api/v5/trade/orders-pending?instType=FUTURES&limit=100"),
            (Endpoint::Pending(Product::Futures, Book::Trigger, Some("1&state=live")), "/api/v5/trade/orders-algo-pending?instType=FUTURES&ordType=trigger&limit=100&after=1%26state%3Dlive"),
        ] {
            let req = api.request(endpoint, Utc::now()).unwrap();
            assert_eq!(req.url().as_str(), format!("https://{host}{path}"));
            assert_eq!(req.method(), Method::GET);
            assert!(req.body().is_none());
            assert_eq!(req.headers().len(), if matches!(endpoint, Endpoint::Time) { 0 } else { 4 });
        }
    }
    assert!(Client::new(creds("https://other.invalid")).is_err());
    let mut bad = creds("global");
    bad.api_key.push('\n');
    assert!(Client::new(bad).is_err());
    let redirect = json!({"code":"0","data":[],"location":"https://other.invalid"});
    assert!(decode(StatusCode::TEMPORARY_REDIRECT, redirect).is_err());
}

#[test]
fn known_signature_covers_encoded_query_headers_are_sensitive() {
    let api = Client::new(creds("global")).unwrap();
    let now = "2025-01-02T03:04:05.678Z".parse().unwrap();
    let req = api
        .request(
            Endpoint::Pending(Product::Swap, Book::Stops, Some("1234567890123456789")),
            now,
        )
        .unwrap();
    assert_eq!(
        req.url().query().unwrap(),
        "instType=SWAP&ordType=conditional%2Coco&limit=100&after=1234567890123456789"
    );
    assert_eq!(req.headers()["ok-access-key"], "mock-key");
    assert_eq!(req.headers()["ok-access-passphrase"], "mock-passphrase");
    assert_eq!(
        req.headers()["ok-access-timestamp"],
        "2025-01-02T03:04:05.678Z"
    );
    // Independently computed from this fixture with Node crypto.createHmac.
    assert_eq!(
        req.headers()["ok-access-sign"],
        "d7EwKs7If9195DbZLn5/Ps34lug5UwlcC0xln0ToZbA="
    );
    assert!(req.headers().values().all(HeaderValue::is_sensitive));
    assert!(!format!("{req:?}").contains("mock-"));
}

#[tokio::test]
async fn permission_check_fails_closed_and_prevents_calls() {
    for perm in [
        json!("read_only,trade"),
        json!("withdraw, read_only"),
        json!("read_only,new"),
        Value::Null,
        json!(""),
    ] {
        let api = Client::fixture(creds("global"), move |path| {
            assert_eq!(path, "/api/v5/account/config");
            success(json!([{"perm":perm}]))
        })
        .unwrap();
        assert_eq!(api.verify().await.unwrap_err(), ApiError::Permission);
        assert_eq!(
            api.fetch(Page::Orders).await.unwrap_err(),
            ApiError::Permission
        );
    }
}

#[tokio::test]
async fn errors_are_sanitized_and_only_auth_errors_close_the_session() {
    let api = verified(|_| json!({"code":"50119","msg":"mock-key"})).await;
    let err = api.fetch(Page::Positions).await.unwrap_err();
    assert!(err.invalidates());
    assert!(!err.message().contains("mock-key"));
    for code in ["50030", "50035", "50120", "50110", "50113", "50012"] {
        let error = decode(StatusCode::OK, json!({"code":code})).unwrap_err();
        assert!(error.invalidates());
    }
    assert_eq!(
        api.fetch(Page::Positions).await.unwrap_err(),
        ApiError::Permission
    );
    for (status, code, expected) in [
        (StatusCode::UNAUTHORIZED, "50102", ApiError::Time),
        (StatusCode::TOO_MANY_REQUESTS, "50011", ApiError::Limited),
        (StatusCode::OK, "50051", ApiError::Unavailable),
        (StatusCode::BAD_GATEWAY, "50026", ApiError::Network),
    ] {
        let err = decode(status, json!({"code":code,"msg":"mock-passphrase"})).unwrap_err();
        assert_eq!(err, expected);
        assert!(!err.invalidates());
        assert!(!err.message().contains("mock-passphrase"));
    }
}

#[tokio::test]
async fn corrects_time_once_and_retries_only_original_request() {
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let api = Client::fixture(creds("eea"), move |path| {
        match count.fetch_add(1, Ordering::SeqCst) {
            0 | 2 => {
                assert_eq!(path, "/api/v5/account/config");
                json!({"code":"50102"})
            }
            1 => {
                assert_eq!(path, "/api/v5/public/time");
                let ts = Utc::now().timestamp_millis() + 100_000;
                success(json!([{"ts":ts.to_string()}]))
            }
            _ => panic!("unexpected extra retry"),
        }
    })
    .unwrap();
    assert_eq!(api.verify().await.unwrap_err(), ApiError::Time);
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    assert!((95_000..=100_000).contains(&api.offset.load(Ordering::Relaxed)));
}

#[tokio::test]
async fn rechecking_expanded_permissions_locks_fetch() {
    let count = AtomicUsize::new(0);
    let api = Client::fixture(creds("global"), move |path| {
        assert_eq!(path, "/api/v5/account/config");
        let perm = if count.fetch_add(1, Ordering::SeqCst) == 0 {
            "read_only"
        } else {
            "read_only,trade"
        };
        success(json!([{"perm":perm}]))
    })
    .unwrap();
    api.verify().await.unwrap();
    assert!(api.verify().await.unwrap_err().invalidates());
    assert_eq!(
        api.fetch(Page::Algos).await.unwrap_err(),
        ApiError::Permission
    );
}

#[tokio::test]
async fn both_product_types_hedged_and_net_positions_have_distinct_keys() {
    let api = verified(|path| {
        if path.ends_with("=SWAP") {
            success(json!([
                {"instType":"SWAP","instId":"ETH-USDT-SWAP","posId":"4","pos":"2","mgnMode":"cross","posSide":"long","upl":"1.2","ccy":"USDT","private":"do not copy"},
                {"instType":"SWAP","instId":"ETH-USDT-SWAP","posId":"5","pos":"1","mgnMode":"isolated","posSide":"short","upl":"-0.1","ccy":"USDT"},
                {"instType":"SWAP","pos":"0"}
            ]))
        } else {
            assert!(path.ends_with("=FUTURES"));
            success(json!([{"instType":"FUTURES","instId":"BTC-USD-270326","posId":"7","pos":"-2.50","mgnMode":"cross","posSide":"net","ccy":"BTC","upl":"0.001","uplRatio":"0.025","liqPx":""}]))
        }
    }).await;
    let rows = api.fetch(Page::Positions).await.unwrap();
    assert_eq!(rows.len(), 3);
    let coin = &rows[0];
    assert_eq!(coin["ccy"], "BTC");
    assert_eq!(coin["upl"], "0.001");
    assert_eq!(coin["direction"], "short");
    assert_eq!(coin["size"], "2.5");
    assert_eq!(coin["uplPercent"], "2.5");
    assert_eq!(coin["liqPx"], "");
    assert_ne!(rows[1]["key"], rows[2]["key"]);
    assert_eq!(rows[1]["direction"], "long");
    assert_eq!(rows[2]["direction"], "short");
    assert_eq!(rows[2]["mgnMode"], "isolated");
    let summary = api.fetch(Page::Summary).await.unwrap();
    assert_eq!(summary[1]["key"], rows[1]["key"]);
    for row in summary {
        assert_eq!(row.as_object().unwrap().len(), 6);
        for key in ["private", "liqPx", "avgPx", "lever", "plans", "mgnMode"] {
            assert!(row.get(key).is_none());
        }
    }
}

fn ordinary(id: u64) -> Value {
    json!({
        "ordId":id.to_string(), "instType":"SWAP", "instId":"BTC-USDT-SWAP",
        "side":"sell", "posSide":"net","reduceOnly":"true","ordType":"limit","px":"90881",
        "state":"partially_filled","sz":"10","accFillSz":"4","fillSz":"1","uTime":"100"
    })
}

#[test]
fn ordinary_partial_fill_preserves_side_and_all_attached_plans() {
    let mut item = ordinary(1);
    item["attachAlgoOrds"] = json!([
        {"tpTriggerPx":"90000","tpTriggerPxType":"last","tpOrdPx":"-1","sz":"2"},
        {"tpTriggerRatio":"0.05","tpTriggerPxType":"last","tpOrdPx":"-1","sz":"3"},
        {"slTriggerRatio":"-0.012","slTriggerPxType":"last","slOrdPx":"-1"},
        {"callbackSpread":"25","activePx":"99788"}
    ]);
    item["tpTriggerPx"] = json!("90000");
    let (_, row) = data::order(&item, "SWAP", None).unwrap();
    assert_eq!(row["remaining"], "6");
    assert_eq!(row["filled"], "4");
    assert_eq!(row["side"], "sell");
    assert_eq!(row["posSide"], "net");
    assert_eq!(row["reduceOnly"], true);
    assert_eq!(row["action"], "closeLong");
    let plans = row["plans"].as_array().unwrap();
    assert_eq!(plans.len(), 4);
    assert_eq!(plans[0], "止盈 2 张 · 最新价 90000 · 市价");
    assert!(plans[1].as_str().unwrap().contains("5%"));
    assert!(plans[2].as_str().unwrap().contains("-1.2%"));
    assert!(plans[3].as_str().unwrap().contains("价距 25"));
}

fn algo(id: u64, kind: &str) -> Value {
    json!({
        "algoId":id.to_string(),"instType":"SWAP","instId":"BTC-USDT-SWAP",
        "side":"sell","posSide":"long","state":"live","sz":"1","ordType":kind
    })
}

#[test]
fn attached_and_standalone_stops_follow_the_same_position_despite_opposite_sides() {
    for (position, open, close, open_action, close_action, tp, sl, expected) in [
        (
            "long",
            "buy",
            "sell",
            "openLong",
            "closeLong",
            "120",
            "80",
            json!([
                "多仓止盈 · 指数价 ≥ 120 · 市价",
                "多仓止损 · 标记价 ≤ 80 · 市价"
            ]),
        ),
        (
            "short",
            "sell",
            "buy",
            "openShort",
            "closeShort",
            "80",
            "120",
            json!([
                "空仓止盈 · 指数价 ≤ 80 · 市价",
                "空仓止损 · 标记价 ≥ 120 · 市价"
            ]),
        ),
    ] {
        let stops = json!({
            "tpTriggerPx":tp, "tpTriggerPxType":"index", "tpOrdPx":"-1",
            "slTriggerPx":sl, "slTriggerPxType":"mark", "slOrdPx":"-1"
        });
        let mut order = ordinary(1);
        order["side"] = json!(open);
        order["posSide"] = json!(position);
        order["reduceOnly"] = json!(false);
        order["attachAlgoOrds"] = json!([stops]);
        let (_, row) = data::order(&order, "SWAP", None).unwrap();
        assert_eq!(row["action"], open_action);
        assert_eq!(row["plans"], expected);

        order["attachAlgoOrds"] = json!([]);
        order
            .as_object_mut()
            .unwrap()
            .extend(stops.as_object().unwrap().clone());
        assert_eq!(
            data::order(&order, "SWAP", None).unwrap().1["plans"],
            expected
        );

        let mut oco = algo(2, "oco");
        oco["side"] = json!(close);
        oco["posSide"] = json!(position);
        oco.as_object_mut()
            .unwrap()
            .extend(stops.as_object().unwrap().clone());
        let (_, row) = data::order(&oco, "SWAP", Some("conditional,oco")).unwrap();
        assert_eq!(row["action"], close_action);
        assert_eq!(row["plans"], expected);
    }
}

#[test]
fn net_stops_need_explicit_closing_intent() {
    let mut item = algo(1, "conditional");
    item["posSide"] = json!("net");
    item["slTriggerPx"] = json!("90");
    item["slTriggerPxType"] = json!("last");
    item["slOrdPx"] = json!("-1");
    let parse = |item: &Value| data::order(item, "SWAP", Some("conditional")).unwrap().1;
    for side in ["sell", "buy"] {
        item["side"] = json!(side);
        for reduce in [Value::Null, json!(false), json!("false")] {
            item["reduceOnly"] = reduce;
            let row = parse(&item);
            assert!(row.get("action").is_none());
            assert_eq!(row["side"], side);
            assert_eq!(row["plans"][0], "止损 · 最新价 90 · 市价");
        }
    }
    item["side"] = json!("buy");
    item["reduceOnly"] = json!(true);
    let row = parse(&item);
    assert_eq!(row["action"], "closeShort");
    assert_eq!(row["plans"][0], "空仓止损 · 最新价 ≥ 90 · 市价");

    item["side"] = json!("sell");
    item["reduceOnly"] = Value::Null;
    item["closeFraction"] = json!("1");
    let row = parse(&item);
    assert_eq!(row["action"], "closeLong");
    assert_eq!(row["plans"][0], "多仓止损 · 最新价 ≤ 90 · 市价");
}

#[test]
fn opening_triggers_and_ratios_do_not_inherit_exit_comparisons() {
    let mut item = algo(1, "trigger");
    item["posSide"] = json!("short");
    item["triggerPx"] = json!("100");
    item["triggerPxType"] = json!("index");
    item["ordPx"] = json!("-1");
    item["attachAlgoOrds"] = json!([{
        "tpTriggerPx":"90", "tpTriggerPxType":"last", "tpOrdPx":"-1",
        "slTriggerRatio":"0.1", "slTriggerPxType":"mark", "slOrdPx":"-1"
    }]);
    let (_, row) = data::order(&item, "SWAP", Some("trigger")).unwrap();
    assert_eq!(row["action"], "openShort");
    assert_eq!(
        row["plans"],
        json!([
            "计划委托 · 指数价 100 · 市价",
            "附带 · 空仓止盈 · 最新价 ≤ 90 · 市价",
            "附带 · 空仓止损 · 标记价 · 触发比例 10% · 市价"
        ])
    );

    let mut item = algo(2, "conditional");
    item["posSide"] = json!("short");
    item["slTriggerPx"] = json!("95");
    item["slTriggerPxType"] = json!("last");
    item["slOrdPx"] = json!("-1");
    let (_, row) = data::order(&item, "SWAP", Some("conditional")).unwrap();
    assert_eq!(row["action"], "openShort");
    assert_eq!(row["plans"][0], "止损 · 最新价 95 · 市价");
}

#[tokio::test]
async fn six_strategy_groups_return_one_row_per_strategy() {
    let calls = Arc::new(std::sync::Mutex::new(HashSet::new()));
    let paths = calls.clone();
    let api = verified(move |path| {
        assert!(paths.lock().unwrap().insert(path.to_owned()));
        if path.contains("FUTURES") {
            return success(json!([]));
        }
        let mut row = if path.contains("conditional%2Coco") {
            let mut row = algo(1, "oco");
            row["tpTriggerPx"] = json!("120");
            row["tpTriggerPxType"] = json!("last");
            row["slTriggerPx"] = json!("80");
            row["slTriggerPxType"] = json!("mark");
            row["slOrdPx"] = json!("-1");
            row["tpOrdPx"] = json!("-1");
            row["closeFraction"] = json!("1");
            row
        } else if path.contains("trigger") {
            let mut row = algo(2, "trigger");
            row["state"] = json!("pause");
            row["triggerPx"] = json!("99");
            row["triggerPxType"] = json!("index");
            row["ordPx"] = json!("102");
            row
        } else {
            assert!(path.contains("move_order_stop"));
            let mut row = algo(3, "move_order_stop");
            row["activePx"] = json!("100");
            row["callbackRatio"] = json!("0.02");
            row
        };
        row["cTime"] = json!("1660000000000");
        success(json!([row]))
    })
    .await;
    let rows = api.fetch(Page::Algos).await.unwrap();
    assert_eq!(calls.lock().unwrap().len(), 6);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["closeAll"], true);
    assert_eq!(
        rows[0]["plans"],
        json!([
            "多仓止盈 · 最新价 ≥ 120 · 市价",
            "多仓止损 · 标记价 ≤ 80 · 市价"
        ])
    );
    assert_eq!(rows[1]["plans"][0], "计划委托 · 指数价 99 · 委托价 102");
    assert_eq!(rows[1]["state"], "pause");
    assert!(rows[2]["plans"][0]
        .as_str()
        .unwrap()
        .contains("回调比例 2%"));
}

#[tokio::test]
async fn paging_deduplicates_long_string_ids_and_probes_after_a_full_page() {
    const FIRST: u64 = 9_007_199_254_740_999;
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let api = verified(move |path| match count.fetch_add(1, Ordering::SeqCst) {
        0 => success((0..100).map(|n| ordinary(FIRST - n)).collect::<Vec<_>>()),
        1 => {
            assert!(path.ends_with(&format!("&after={}", FIRST - 99)));
            let mut rows: Vec<_> = (99..199).map(|n| ordinary(FIRST - n)).collect();
            rows[0]["uTime"] = json!("110");
            rows[0]["accFillSz"] = json!("8");
            success(rows)
        }
        2 => {
            assert!(path.ends_with(&format!("&after={}", FIRST - 198)));
            success(json!([]))
        }
        3 => {
            assert!(path.contains("FUTURES"));
            success(json!([]))
        }
        _ => panic!("unexpected page"),
    })
    .await;
    let rows = api.fetch(Page::Orders).await.unwrap();
    assert_eq!(rows.len(), 199);
    let boundary_id = (FIRST - 99).to_string();
    assert!(rows
        .iter()
        .any(|row| row["key"] == boundary_id && row["remaining"] == "2"));
    assert_eq!(calls.load(Ordering::SeqCst), 4);
}

#[tokio::test]
async fn cursor_loop_failed_strategy_page_and_missing_product_never_publish() {
    let stalled = verified(|_| success((0..100).map(ordinary).collect::<Vec<_>>())).await;
    assert_eq!(
        stalled.fetch(Page::Orders).await.unwrap_err(),
        ApiError::Incomplete
    );
    let failed = verified(|path| {
        if path.contains("after=") {
            assert!(path.ends_with("&after=99"));
            json!({"code":"50026"})
        } else {
            success((0..100).map(|n| algo(n, "conditional")).collect::<Vec<_>>())
        }
    })
    .await;
    assert!(failed.fetch(Page::Algos).await.is_err());
    let missing = verified(|path| {
        if path.contains("SWAP") {
            success(json!([]))
        } else {
            json!({"code":"50011"})
        }
    })
    .await;
    assert_eq!(
        missing.fetch(Page::Positions).await.unwrap_err(),
        ApiError::Limited
    );
}

#[test]
fn invalid_critical_fields_are_not_empty_positions_or_zero_orders() {
    assert!(data::position(&json!({"pos":"invalid"}), "SWAP", false).is_err());
    let mut item = ordinary(1);
    item["ordId"] = Value::Null;
    assert!(data::order(&item, "SWAP", None).is_err());
    let mut item = ordinary(1);
    item["accFillSz"] = json!("23");
    assert!(data::order(&item, "SWAP", None).is_err());
    let mut item = ordinary(1);
    item["accFillSz"] = json!("0.7");
    item["sz"] = json!("1.1");
    assert_eq!(
        data::order(&item, "SWAP", None).unwrap().1["remaining"],
        "0.4"
    );
}
