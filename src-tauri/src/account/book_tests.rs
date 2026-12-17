use super::*;
use serde_json::json;

fn position(id: &str, size: &str, time: &str) -> Value {
    json!({
        "instType":"SWAP","instId":"BTC-USDT-SWAP","posId":id,"posSide":"net","pos":size,
        "mgnMode":"cross","uTime":time,"markPx":"65000","ccy":"USDT","upl":"12","uplRatio":"0.12",
        "ctType":"linear","ctVal":"0.01","ctMult":"1","ctValCcy":"BTC",
        "privateField":"must not reach the view"
    })
}

fn order(state: &str, filled: &str, time: &str) -> Value {
    json!({
        "instType":"SWAP","instId":"BTC-USDT-SWAP","ordId":"90071992547409931",
        "ordType":"limit","state":state,"side":"buy","posSide":"long","px":"65100",
        "sz":"10","accFillSz":filled,"cTime":"98","uTime":time
    })
}

fn algo(kind: &str, state: &str, time: &str) -> Value {
    json!({
        "instType":"FUTURES","instId":"ETH-USD-270326","algoId":"90071992547409953",
        "ordType":kind,"state":state,"side":"sell","posSide":"long","closeFraction":"1",
        "triggerPx":"3345","triggerPxType":"mark","ordPx":"-1","callbackRatio":"0.01",
        "cTime":"100","uTime":time
    })
}

#[test]
fn position_pushes_handle_out_of_order_delivery_close_and_reopen() {
    let mut book = Book::new(
        Page::Positions,
        vec![position("A", "2", "1"), position("B", "-3", "1")],
    )
    .unwrap();
    assert_eq!(book.instruments(), ["BTC-USDT-SWAP"]);
    let mut recent = position("A", "4", "3");
    recent["pTime"] = "7".into();
    let mut delayed = position("A", "5", "3");
    delayed["pTime"] = "6".into();
    book.update("positions", vec![recent, delayed, position("A", "0", "2")])
        .unwrap();
    assert_eq!(book.revision(), 1);
    assert_eq!(book.official()[0]["size"], "4");
    assert_eq!(book.official()[1]["direction"], "short");

    book.update(
        "positions",
        vec![position("A", "0", "8"), position("A", "4", "8")],
    )
    .unwrap();
    assert_eq!(book.positions(), vec![position("B", "-3", "1")]);
    book.update("positions", vec![position("B", "0", "9")])
        .unwrap();
    assert!(book.instruments().is_empty());
    book.update("positions", vec![position("A", "-1", "10")])
        .unwrap();
    assert_eq!(book.official()[0]["direction"], "short");
    assert_eq!(book.official()[0]["size"], "1");
}

#[test]
fn reconciles_concurrent_open_close_resize_and_newer_rest_rows() {
    let mut book = Book::new(
        Page::Positions,
        vec![
            position("A", "1", "1"),
            position("B", "1", "1"),
            position("C", "1", "1"),
        ],
    )
    .unwrap();
    let started = book.revision();
    book.update(
        "positions",
        vec![
            position("A", "0", "3"),
            position("B", "2", "3"),
            position("D", "1", "3"),
            position("E", "1", "3"),
        ],
    )
    .unwrap();
    // C was absent from REST and unchanged in the stream. D was opened during
    // pagination. E's REST row is newer than the push that arrived mid-request.
    let snapshot = Book::new(
        Page::Positions,
        vec![
            position("A", "1", "1"),
            position("B", "1", "1"),
            position("E", "7", "4"),
        ],
    )
    .unwrap();
    book.reconcile(snapshot, started);
    let rows = book.official();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["size"], "2");
    assert_eq!(rows[1]["size"], "1");
    assert_eq!(rows[2]["size"], "7");
    assert_eq!(book.revision(), 4);
    assert!(book.entries["A"].display.is_none());
    assert!(!book.entries.contains_key("C"));

    // Even a request started after the pushes may return old rows.
    let snapshot = Book::new(
        Page::Positions,
        vec![position("A", "1", "2"), position("B", "1", "2")],
    )
    .unwrap();
    book.reconcile(snapshot, book.revision());
    assert_eq!(book.positions(), vec![position("B", "2", "3")]);
    let empty = Book::new(Page::Positions, vec![]).unwrap();
    book.reconcile(empty, book.revision());
    assert!(book.entries.is_empty());
}

#[test]
fn ordinary_orders_show_partial_fill_then_disappear_without_resurrection() {
    for end in ["canceled", "filled", "mmp_canceled"] {
        let mut book = Book::new(Page::Orders, vec![order("live", "0", "100")]).unwrap();
        let started = book.revision();
        book.update(
            "orders",
            vec![
                order("partially_filled", "4.25", "102"),
                order("live", "0", "101"),
                order("partially_filled", "4.2", "102"),
                order("live", "0", "102"),
            ],
        )
        .unwrap();
        book.reconcile(Book::new(Page::Orders, vec![]).unwrap(), started);
        let rows = book.official();
        assert_eq!(rows[0]["filled"], "4.25");
        assert_eq!(rows[0]["remaining"], "5.75");
        assert_eq!(rows[0]["key"], "90071992547409931");
        assert!(book.instruments().is_empty());
        let delayed =
            Book::new(Page::Orders, vec![order("partially_filled", "4.2", "102")]).unwrap();
        book.reconcile(delayed, book.revision());
        assert_eq!(book.official(), rows);

        book.update(
            "orders",
            vec![order(end, "10", "103"), order("live", "0", "104")],
        )
        .unwrap();
        assert!(book.official().is_empty());
        let stale =
            Book::new(Page::Orders, vec![order("partially_filled", "4.25", "102")]).unwrap();
        book.reconcile(stale, book.revision());
        assert!(book.official().is_empty());
        assert_eq!(book.entries.len(), 1);
        book.reconcile(Book::new(Page::Orders, vec![]).unwrap(), book.revision());
        assert!(book.entries.is_empty());
    }
}

#[test]
fn pending_strategy_orders_finish_on_trigger_failure_or_cancel() {
    for (channel, kind, end) in [
        ("orders-algo", "trigger", "effective"),
        ("orders-algo", "oco", "partially_failed"),
        ("orders-algo", "conditional", "order_failed"),
        ("algo-advance", "move_order_stop", "canceled"),
    ] {
        let mut book = Book::new(Page::Algos, vec![]).unwrap();
        book.update(channel, vec![algo(kind, "live", "101")])
            .unwrap();
        assert_eq!(book.official()[0]["closeAll"], true);
        book.update(channel, vec![algo(kind, "pause", "102")])
            .unwrap();
        assert_eq!(book.official()[0]["state"], "pause");
        let started = book.revision();
        book.update(channel, vec![algo(kind, end, "103")]).unwrap();
        let old = Book::new(Page::Algos, vec![algo(kind, "live", "101")]).unwrap();
        book.reconcile(old, started);
        assert!(book.official().is_empty());
        book.update("algo-advance", vec![algo("twap", "live", "104")])
            .unwrap();
        assert!(book.official().is_empty());
    }
}

#[test]
fn malformed_pushes_and_wrong_channels_do_not_apply_partial_updates() {
    let mut book = Book::new(Page::Orders, vec![order("live", "0", "100")]).unwrap();
    let before = book.official();
    for (field, value) in [
        ("instType", "SPOT"),
        ("ordId", ""),
        ("state", "invalid"),
        ("accFillSz", "11"),
    ] {
        let mut broken = order("partially_filled", "2", "101");
        broken[field] = value.into();
        assert_eq!(
            book.update("orders", vec![order("canceled", "0", "101"), broken]),
            Err(ApiError::Incomplete)
        );
    }
    assert_eq!(
        book.update("positions", vec![position("A", "2", "102")]),
        Err(ApiError::Incomplete)
    );
    assert_eq!(book.official(), before);
    assert_eq!(book.revision(), 0);
    assert!(matches!(
        Book::new(Page::Positions, vec![position("A", "bad", "1")]),
        Err(ApiError::Incomplete)
    ));
}

#[test]
fn live_estimates_do_not_overwrite_official_rows_or_expose_raw_fields() {
    for page in [Page::Summary, Page::Positions] {
        let raw = position("A", "2", "100");
        let mut book = Book::new(page, vec![raw.clone()]).unwrap();
        let marks = HashMap::from([(
            "BTC-USDT-SWAP".into(),
            json!({
                "instId":"BTC-USDT-SWAP","markPx":"65100","ts":"101"
            }),
        )]);
        let pricing = Pricing::default();
        let rows = book.rows(Some((&pricing, &marks)));
        assert_eq!(rows[0]["estimated"], true);
        assert_eq!(rows[0]["upl"], "14");
        assert!(rows[0].get("privateField").is_none());
        if page == Page::Positions {
            assert_eq!(rows[0]["markPx"], "65100");
            assert_eq!(rows[0]["uplPercent"], "14");
        } else {
            assert!(rows[0].get("markPx").is_none());
            assert!(rows[0].get("uplPercent").is_none());
        }
        assert_eq!(book.positions(), vec![raw]);
        assert_eq!(book.official()[0]["upl"], "12");
        assert!(book.official()[0].get("estimated").is_none());
        book.update("positions", vec![position("A", "3", "102")])
            .unwrap();
        assert_eq!(book.rows(Some((&pricing, &marks))), book.official());
    }
}
