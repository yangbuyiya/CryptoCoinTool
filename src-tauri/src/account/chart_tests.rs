use super::*;
use crate::account::{
    book::Book,
    tests::{isolated, sample, wait_update},
};
use crypto_coin_tool::store::Exchange;
use std::sync::{atomic::Ordering, Arc};

const INST: &str = "BTC-USDT-SWAP";
fn all() -> Preferences {
    Preferences {
        enabled: true,
        ..Preferences::default()
    }
}

#[test]
fn prefs_default_off_separate_atomic_unknown_version_is_preserved() {
    let dir = tempfile::tempdir().unwrap();
    let file = Settings(dir.path().to_owned());
    assert_eq!(file.access(None).unwrap(), Preferences::default());
    assert!(Preferences::default().categories().is_empty());
    let only_positions = Preferences {
        orders: false,
        tp: false,
        sl: false,
        ..all()
    };
    assert_eq!(only_positions.categories(), [Page::Positions]);
    file.access(Some(only_positions)).unwrap();
    assert_eq!(file.access(None).unwrap(), only_positions);
    let path = dir.path().join("chart-layers.json");
    let saved = fs::read_to_string(&path).unwrap();
    assert!(!saved.contains(INST));
    fs::write(&path, r#"{"version":20}"#).unwrap();
    assert!(file.access(Some(all())).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), r#"{"version":20}"#);
    fs::write(&path, b"broken").unwrap();
    assert!(file.access(None).is_err());
    assert_eq!(file.access(None).unwrap(), Preferences::default());
}

#[test]
fn exact_owner_and_no_old_token_can_stop_the_next_consumer() {
    let pairs = [Pair {
        exchange: Exchange::Binance,
        symbol: "BTCUSDT".into(),
        base: "BTC".into(),
        quote: "USDT".into(),
    }];
    assert!(matches(&pairs, "BTCUSDT", INST));
    assert!(!matches(&pairs, "BTC-USDT", INST));
    assert!(!matches(&pairs, "BTCUSDT", "BTC-USDT-270326"));
    let dir = tempfile::tempdir().unwrap();
    let account = isolated(&dir);
    account.view_active.store(true, Ordering::Release);
    *account.consumer.lock().unwrap() = 5;
    let stop = account.stop.subscribe();
    account.release_consumer(4);
    assert!(!stop.has_changed().unwrap());
    account.release_consumer(5);
    assert!(stop.has_changed().unwrap());
    assert!(account.require_consumer(5).is_err());
}

#[test]
fn scopes_one_swap_filters_fields_and_removes_cancelled_orders() {
    let order = json!({"instType":"SWAP","instId":INST,"ordId":"sensitive-id",
        "ordType":"limit","sz":"3","accFillSz":"1","px":"101","side":"buy","posSide":"long",
        "state":"partially_filled","tdMode":"isolated",
        "attachAlgoOrds":[{"tpTriggerPx":"111","tpTriggerPxType":"index","tpOrdPx":"110","sz":"1"},
                          {"tpTriggerPx":"121","tpOrdPx":"-1","sz":"2"},
                          {"slTriggerRatio":"0.1","slOrdPx":"-1"}]});
    let mut book = Book::scoped(
        Page::Orders,
        vec![
            order,
            json!({"instType":"FUTURES","instId":"BTC-USDT-270326"}),
            json!({"instType":"SWAP","instId":"ETH-USDT-SWAP"}),
        ],
        Some(INST),
    )
    .unwrap();
    let rows = book.official();
    assert_eq!(rows.len(), 1);
    let prefs = Preferences {
        orders: false,
        ..all()
    };
    let out = prefs.project(Page::Orders, INST, rows[0].clone()).unwrap();
    assert_eq!(out["mgnMode"], "isolated");
    assert!(out.get("px").is_none() && out.get("key").is_none());
    assert_eq!(out["plans"][0]["price"], "111");
    assert_eq!(
        out["plans"][0]["label"],
        "多仓止盈 1 张 · 指数价 ≥ 111 · 委托价 110"
    );
    assert_eq!(out["plans"][1]["price"], "121");
    assert_eq!(out["plans"][2]["price"], "");
    assert!(out["plans"][2]["label"]
        .as_str()
        .unwrap()
        .contains("触发比例"));
    book.update(
        "orders",
        vec![json!({"instType":"SWAP","ordId":"sensitive-id","state":"canceled"})],
    )
    .unwrap();
    assert!(book.official().is_empty());
}

#[test]
fn trigger_basis_and_execution_preserve_unknown_net_and_both_directions() {
    for (side, position, reduce, expected) in [
        ("sell", "long", false, "多仓止损 · 标记价 ≤ 102 · 市价"),
        ("buy", "short", false, "空仓止损 · 标记价 ≥ 102 · 市价"),
        ("buy", "net", true, "空仓止损 · 标记价 ≥ 102 · 市价"),
        ("sell", "net", false, "止损 · 标记价 102 · 市价"),
        ("buy", "long", false, "止损 · 标记价 102 · 市价"),
        ("sell", "short", false, "止损 · 标记价 102 · 市价"),
    ] {
        let row = json!({"instType":"SWAP","instId":INST,"algoId":"private-order",
            "ordType":"oco","side":side,"posSide":position,"state":"live","sz":"1","reduceOnly":reduce,
            "slTriggerPx":"102","slTriggerPxType":"mark","slOrdPx":"-1",
            "tpTriggerPx":"90","tpTriggerPxType":"index","tpOrdPx":"89"});
        let book = Book::scoped(Page::Algos, vec![row], Some(INST)).unwrap();
        let projected = all()
            .project(Page::Algos, INST, book.official().pop().unwrap())
            .unwrap();
        assert_eq!(projected["plans"][1]["label"], expected);
        assert_eq!(projected["plans"][1]["price"], "102");
        assert!(projected["plans"][0]["label"]
            .as_str()
            .unwrap()
            .contains("指数价"));
        assert!(projected["plans"][0]["label"]
            .as_str()
            .unwrap()
            .ends_with("委托价 89"));
    }
}

#[tokio::test]
async fn simultaneous_categories_refresh_and_stop_together() {
    let dir = tempfile::tempdir().unwrap();
    let account = Arc::new(isolated(&dir));
    account.connect(Some(sample()), false).await.unwrap();
    let fixture = account.demo.as_ref().unwrap();
    fixture.hedged.store(true, Ordering::Release);
    let stop = account.stop.subscribe();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let work = account.clone();
    let task = tokio::spawn(async move {
        run(&work, INST, all(), stop, |frame| {
            tx.send(json!(frame)).is_ok()
        })
        .await
    });
    let mut synced = std::collections::HashSet::new();
    wait_update(&mut rx, |frame| {
        let serialized = frame.to_string();
        for marker in [
            "90071992547",
            "ETH-USD",
            "apiKey",
            "secretKey",
            "passphrase",
            "raw response",
        ] {
            assert!(!serialized.contains(marker));
        }
        if frame["update"]["state"] == "live" && frame["update"]["rows"].is_array() {
            let page = frame["page"].as_str().unwrap();
            let rows = frame["update"]["rows"].as_array().unwrap();
            assert_eq!(rows.len(), if page == "orders" { 1 } else { 2 });
            synced.insert(page.to_owned());
        }
        synced.len() == 3
    })
    .await;
    fixture.filled.store(true, Ordering::Release);
    fixture.hedged.store(false, Ordering::Release);
    let mut removed = [false, false];
    wait_update(&mut rx, |frame| {
        if let Some(rows) = frame["update"]["rows"].as_array() {
            removed[0] |= frame["page"] == "orders" && rows.is_empty();
            removed[1] |= frame["page"] == "positions" && rows.len() == 1;
        }
        removed == [true, true]
    })
    .await;
    account.stop(false);
    task.await.unwrap().unwrap();
}
