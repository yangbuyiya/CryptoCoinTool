use super::*;
use crypto_coin_tool::{
    candles::Candle,
    interval::Interval,
    store::{Exchange, Pair},
};
pub(super) fn bar(i: u64, price: f64) -> Candle {
    Candle {
        time: (i + 1000) * 60,
        open: price,
        high: price,
        low: price,
        close: price,
        volume: 1.,
    }
}
pub(super) fn sample() -> (Book, Config) {
    let c = Condition {
        owner: "BTCUSDT".into(),
        symbol: "BTCUSDT".into(),
        version: 1,
        interval: Interval::Minute,
        up: true,
        kind: "channel".into(),
        params: json!({"window":2}),
    };
    let mut state = c.start().unwrap();
    state.apply(&c, &[bar(0, 10.), bar(1, 11.)], true).unwrap();
    let mut cfg = Config::default();
    cfg.watchlist.push(Pair {
        base: "BTC".into(),
        quote: "USDT".into(),
        exchange: Exchange::Binance,
        symbol: c.owner.clone(),
    });
    cfg.indicator_owners.insert(c.owner.clone(), "first".into());
    (
        Book {
            serial: 1,
            rules: vec![Rule {
                id: 1,
                revision: 1,
                owner_key: "first".into(),
                condition: c,
                state: Some(state),
                status: "监测中".into(),
            }],
            history: vec![],
        },
        cfg,
    )
}
#[test]
fn paused_on_removal_and_isolated_bad_file() {
    let (b, mut cfg) = sample();
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("settings.json");
    let s = Service::new(&p);
    s.write(|book| {
        *book = b;
        Ok(())
    })
    .unwrap();
    assert!(Service::new(&p)
        .read(|book| book.rules[0].active(&cfg))
        .unwrap());
    cfg.indicator_owners.clear();
    assert!(!s.read(|book| book.rules[0].active(&cfg)).unwrap());
    std::fs::write(&s.path, "bad").unwrap();
    assert!(Service::new(&p).read(|_| ()).is_err());
    assert_eq!(std::fs::read_to_string(&s.path).unwrap(), "bad");
}
#[test]
fn both_averages_require_confirmed_cross_and_skip_duplicates() {
    let (mut b, _) = sample();
    let c = &mut b.rules[0].condition;
    for kind in ["ma", "ema"] {
        for up in [true, false] {
            c.kind = kind.into();
            c.up = up;
            c.params = json!({"fast":1,"slow":2});
            let mut state = c.start().unwrap();
            let equal = [bar(0, 10.), bar(1, 10.), bar(2, 10.)];
            assert!(state.apply(c, &equal, true).unwrap().is_none());
            assert!(state.apply(c, &equal, false).unwrap().is_none());
            let signal = bar(3, if up { 11. } else { 9. });
            let hit = state.apply(c, &[signal], false).unwrap().unwrap();
            assert_eq!(hit.time, 1004 * 60000);
        }
    }
}

#[test]
fn chart_and_scheduler_agree_on_both_supertrend_flips() {
    let (mut b, _) = sample();
    let c = &mut b.rules[0].condition;
    c.kind = "supertrend".into();
    c.params = json!({"period":1,"multiplier":1});
    let mut bars: Vec<_> = [10., 11., 12., 13., 12., 11.]
        .into_iter()
        .enumerate()
        .map(|(i, p)| bar(i as u64, p))
        .collect();
    bars[0].low = 9.;
    bars[0].high = 11.;
    bars[1].low = 10.;
    bars[1].high = 13.;
    let out = crypto_coin_tool::indicators::calculate(
        &bars,
        c.interval,
        false,
        &[],
        None,
        &c.kind,
        &c.params,
    )
    .unwrap();
    for (up, idx) in [(true, 3), (false, 5)] {
        c.up = up;
        let mut state = c.start().unwrap();
        state.apply(c, &bars[..1], true).unwrap();
        let hit = state.apply(c, &bars[1..], false).unwrap().unwrap();
        assert_eq!(hit.time, (bars[idx].time + 60) * 1000);
        assert_eq!(
            out.series["direction"][idx],
            Some(if up { 1. } else { -1. })
        );
    }
}

#[test]
fn all_four_use_only_the_previous_confirmed_boundary() {
    let (mut b, _) = sample();
    let c = &mut b.rules[0].condition;
    for kind in ["swing", "trend", "zone", "channel"] {
        c.kind = kind.into();
        c.params = if kind == "channel" {
            json!({"window":2})
        } else {
            json!({"left":1,"right":1})
        };
        for up in [true, false] {
            c.up = up;
            let bars: Vec<_> = [9., 10., 9., 10., 9., 10., 11.]
                .into_iter()
                .enumerate()
                .map(|(i, p)| bar(i as u64, if up { p } else { 20. - p }))
                .collect();
            let mut state = c.start().unwrap();
            assert!(state.apply(c, &bars[..2], true).unwrap().is_none());
            assert!(state.apply(c, &bars[2..6], false).unwrap().is_none());
            let out = crypto_coin_tool::indicators::calculate(
                &bars,
                c.interval,
                false,
                &[],
                None,
                kind,
                &c.params,
            )
            .unwrap();
            let hit = state.apply(c, &bars[6..], false).unwrap().unwrap();
            assert_eq!(
                hit.level,
                out.series[if up { "resistance" } else { "support" }][5]
            );
            assert_eq!(hit.level, Some(10.));
            assert_eq!(hit.time, 1007 * 60000);
        }
    }
}

#[test]
fn failed_commit_leaves_baseline_intact() {
    let (book, _) = sample();
    let dir = tempfile::tempdir().unwrap();
    let s = Service::new(&dir.path().join("settings.json"));
    s.write(|b| {
        *b = book;
        Ok(())
    })
    .unwrap();
    std::fs::remove_file(&s.path).unwrap();
    std::fs::create_dir(&s.path).unwrap();
    assert!(s
        .write(|b| {
            b.rules.clear();
            Ok(())
        })
        .is_err());
    assert_eq!(s.read(|b| b.rules.len()).unwrap(), 1);
}
