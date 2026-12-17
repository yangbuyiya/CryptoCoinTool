use super::*;
use crate::{
    market::MAX_QUOTE_AGE_MS,
    watchlist::{self, demo_catalog, WatchlistEdit},
};
use serde_json::json;

const SPOT: &str = "BTCUSDT";
const MARK: &str = "okx:mark:BTC-USDT-SWAP";
const LAST: &str = "okx:last:BTC-USDT-SWAP";

fn config() -> Config {
    Config {
        watchlist: demo_catalog(),
        ..Config::default()
    }
}

fn quote(key: &str, price: i64) -> Quote {
    Quote {
        symbol: key.to_owned(),
        price: price.into(),
        change: None,
        time_ms: 1000,
    }
}

fn add(source: AlertSource, side: Side, kind: RuleKind) -> Edit {
    serde_json::from_value(json!({
        "type":"add", "symbol":SPOT, "kind":kind, "target":"100", "source":source, "side":side
    }))
    .unwrap()
}

#[test]
fn both_bases_support_each_direction_and_include_equality() {
    use Comparison::*;
    use RuleKind::*;
    use Side::*;
    for (source, key) in [(AlertSource::OkxLast, LAST), (AlertSource::OkxMark, MARK)] {
        for (side, kind, expected, miss) in [
            (Long, TakeProfit, AtOrAbove, 99),
            (Long, StopLoss, AtOrBelow, 101),
            (Short, TakeProfit, AtOrBelow, 101),
            (Short, StopLoss, AtOrAbove, 99),
        ] {
            let mut config = config();
            let edit = add(source, side, kind);
            assert_eq!(
                pending_price_key(&config, &edit).unwrap().as_deref(),
                Some(key)
            );
            apply(&mut config, edit).unwrap();
            assert_eq!(config.rules[0].comparison, expected);
            assert!(record_matches(&mut config, &quote(key, miss), 1000, false, None).is_empty());
            let records = record_matches(&mut config, &quote(key, 100), 1000, false, None);
            assert_eq!(records.len(), 1);
            assert_eq!(
                (records[0].source, records[0].side, records[0].comparison),
                (source, Some(side), expected)
            );
            assert!(perpetual_keys(&config).is_empty());
            assert!(record_matches(&mut config, &quote(key, 100), 1000, false, None).is_empty());
        }
    }
}

#[test]
fn spot_mark_last_and_removed_owners_do_not_cross_trigger() {
    let mut config = config();
    for source in [
        AlertSource::Spot,
        AlertSource::OkxMark,
        AlertSource::OkxLast,
    ] {
        apply(&mut config, add(source, Side::Short, RuleKind::TakeProfit)).unwrap();
    }
    for (id, key) in [(1, SPOT), (3, LAST)] {
        let records = record_matches(&mut config, &quote(key, 98), 1000, false, None);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].rule_id, id);
    }
    assert_eq!(perpetual_keys(&config), [MARK]);
    assert!(record_matches(
        &mut config,
        &quote(MARK, 90),
        1001 + MAX_QUOTE_AGE_MS,
        false,
        None
    )
    .is_empty());
    watchlist::apply(
        &mut config,
        &[],
        WatchlistEdit::Remove {
            symbol: SPOT.into(),
        },
    )
    .unwrap();
    assert!(perpetual_keys(&config).is_empty());
    assert!(record_matches(&mut config, &quote(MARK, 90), 1000, false, None).is_empty());
    assert!(apply(
        &mut config,
        Edit::SetEnabled {
            id: 2,
            enabled: true
        }
    )
    .is_err());
}

#[test]
fn invalid_direction_and_unsupported_perpetual_buy_are_rejected() {
    let source = AlertSource::OkxMark;
    assert!(validate_direction(RuleKind::Buy, None, None, source, None).is_err());
    assert!(validate_direction(RuleKind::StopLoss, None, None, source, None).is_err());
    assert!(validate_direction(
        RuleKind::TakeProfit,
        Some(Comparison::AtOrAbove),
        None,
        source,
        Some(Side::Short)
    )
    .is_err());
    let origin = Origin {
        side: Side::Short,
        level: Level::Tp1,
        interval: crate::store::Interval::Hour,
        closed_at_ms: 3_600_000,
    };
    assert!(validate_direction(
        RuleKind::TakeProfit,
        None,
        Some(origin),
        source,
        Some(Side::Long)
    )
    .is_err());
    assert_eq!(
        validate_direction(RuleKind::TakeProfit, None, Some(origin), source, None).unwrap(),
        Comparison::AtOrBelow
    );
}

#[test]
fn submission_requires_exact_fresh_quote_and_confirmation_binds_basis() {
    let temp = tempfile::tempdir().unwrap();
    let mut store = Store::open(temp.path().join("settings.json")).unwrap();
    store
        .edit(|c| {
            *c = config();
            Ok(())
        })
        .unwrap();
    let mut submissions = Submissions::default();
    let short = |source| add(source, Side::Short, RuleKind::StopLoss);
    let edit = short(AlertSource::OkxMark);
    for (value, now) in [
        (None, 1000),
        (Some(quote(SPOT, 111)), 1000),
        (Some(quote(LAST, 111)), 1000),
        (Some(quote(MARK, 111)), 1001 + MAX_QUOTE_AGE_MS),
    ] {
        assert!(submissions
            .submit(&mut store, edit.clone(), None, |_| value, now)
            .is_err());
    }
    let price = |key: &str| Some(quote(key, 111));
    let (Submission::Confirm { token, .. }, _) = submissions
        .submit(&mut store, edit.clone(), None, price, 1000)
        .unwrap()
    else {
        panic!("expected confirmation")
    };
    assert!(submissions
        .submit(
            &mut store,
            short(AlertSource::OkxLast),
            Some(token),
            price,
            1000
        )
        .is_err());
    assert!(store.config().rules.is_empty());
    let (_, records) = submissions
        .submit(&mut store, edit, Some(token), price, 1000)
        .unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].side, Some(Side::Short));
    let enable = Edit::SetEnabled {
        id: 1,
        enabled: true,
    };
    assert_eq!(
        pending_price_key(store.config(), &enable)
            .unwrap()
            .as_deref(),
        Some(MARK)
    );
    assert!(matches!(
        submissions
            .submit(&mut store, enable, None, price, 1000)
            .unwrap()
            .0,
        Submission::Confirm { .. }
    ));
}

#[test]
fn legacy_rules_stay_spot_and_perpetual_edits_round_trip_with_a_backup() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("settings.json");
    let mut store = Store::open(path.clone()).unwrap();
    let legacy: Edit = serde_json::from_value(json!({
        "type":"add","symbol":SPOT,"kind":"takeProfit","target":"90","comparison":"atOrBelow"
    }))
    .unwrap();
    store
        .edit(|c| {
            *c = config();
            apply(c, legacy)
        })
        .unwrap();
    let original = std::fs::read(&path).unwrap();
    assert_eq!(store.config().version, 3);
    assert_eq!(store.config().rules[0].source, AlertSource::Spot);
    store
        .edit(|c| {
            apply(
                c,
                add(AlertSource::OkxMark, Side::Long, RuleKind::TakeProfit),
            )
        })
        .unwrap();
    assert_eq!(store.config().version, 4);
    assert_eq!(
        std::fs::read(path.with_extension("v3.bak")).unwrap(),
        original
    );
    let edit: Edit = serde_json::from_value(json!({
        "type":"update","id":2,"kind":"takeProfit","target":"91","side":"short","source":"okxLast"
    }))
    .unwrap();
    store.edit(|c| apply(c, edit)).unwrap();
    let reopened = Store::open(path).unwrap();
    assert_eq!(reopened.config(), store.config());
    assert_eq!(reopened.config().rules[0].quote_key(), SPOT);
    assert_eq!(reopened.config().rules[1].comparison, Comparison::AtOrBelow);
    assert_eq!(perpetual_keys(reopened.config()), [LAST]);
}
