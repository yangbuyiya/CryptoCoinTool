use super::*;
use serde_json::json;

const HOUR: u64 = 3600;
fn candle(i: usize, price: f64) -> Candle {
    Candle {
        time: i as u64 * HOUR,
        open: price,
        high: price,
        low: price,
        close: price,
        volume: 1.,
    }
}
fn samples(prices: &[f64]) -> Vec<Candle> {
    prices
        .iter()
        .enumerate()
        .map(|(i, p)| candle(i, *p))
        .collect()
}
fn eval(bars: &[Candle], id: &str, params: Value) -> Output {
    calculate(bars, Interval::Hour, true, &[], None, id, &params).unwrap()
}
fn approx(x: Option<f64>, expected: f64) {
    let actual = x.unwrap();
    assert!((actual - expected).abs() < 1e-12, "{actual} != {expected}");
}
#[test]
fn parameters_are_typed_and_bounded() {
    for (id, params) in [
        ("unknown", json!({})),
        ("ema", json!({"period":0})),
        ("ma", json!({"period":2.2})),
        ("atr", json!({"period":"14"})),
        ("rsi", json!({"period":501})),
        ("boll", json!({"multiplier":0})),
        ("macd", json!({"fast":12,"slow":12})),
        ("supertrend", json!({"period":-2})),
        ("channel", json!({"period":2})),
        ("zone", json!({"left":101})),
        ("zone", json!({"touches":1})),
        ("trend", json!({"right":0})),
        ("zone", json!({"tolerance":0})),
        ("vpvr", json!({"bins":201})),
        ("kdj", json!({"d":0})),
        ("pivot", Value::Null),
    ] {
        assert!(validate(id, &params).is_err(), "{id} {params}");
    }
    assert!(validate(
        "zone",
        &json!({"left":1,"right":100,"tolerance":0.001,"touches":100})
    )
    .is_ok());
}
#[test]
fn average_seeds_and_population_variance() {
    let bars = samples(&[1., 2., 3., 4., 7.]);
    let p = json!({"period":3});
    let ma = eval(&bars, "ma", p.clone());
    let ema = eval(&bars, "ema", p.clone());
    assert_eq!(
        ma.series["value"],
        [None, None, Some(2.), Some(3.), Some(14. / 3.)]
    );
    assert_eq!(
        ema.series["value"],
        [None, None, Some(2.), Some(3.), Some(5.)]
    );
    assert_eq!(
        eval(&bars, "ema", json!({"period":1})).series["value"][4],
        Some(7.)
    );
    let boll = eval(&bars, "boll", p);
    assert_eq!(boll.series["middle"], ma.series["value"]);
    approx(boll.series["upper"][3], 3. + 2. * (2_f64 / 3.).sqrt());
    approx(boll.series["lower"][3], 3. - 2. * (2_f64 / 3.).sqrt());
}

#[test]
fn true_range_jumps_and_confirmed_supertrend_reversals() {
    let mut bars = samples(&[10., 16., 17.]);
    bars[0].low = 9.;
    bars[0].high = 11.;
    assert_eq!(
        eval(&bars, "atr", json!({"period":2})).series["value"],
        [None, Some(4.), Some(2.5)]
    );
    let mut rows = samples(&[10., 11., 12., 13., 12., 11.]);
    rows[0].low = 9.;
    rows[0].high = 11.;
    rows[1].low = 10.;
    rows[1].high = 13.;
    let result = eval(&rows, "supertrend", json!({"period":1,"multiplier":1}));
    assert_eq!(
        result.series["direction"],
        [-1., -1., -1., 1., 1., -1.].map(Some)
    );
    assert_eq!(
        result.series["upper"],
        [Some(12.), Some(12.), Some(12.), None, None, Some(12.)]
    );
    assert_eq!(
        result.series["lower"],
        [None, None, None, Some(12.), Some(12.), None]
    );
}

#[test]
fn oscillators_do_not_turn_missing_denominators_into_signals() {
    let flat = samples(&[10., 10., 10., 11., 11., 11., 10.]);
    let p = json!({"period":2});
    let rsi = eval(&flat, "rsi", p.clone());
    assert_eq!(rsi.series["value"][..4], [None, None, None, Some(100.)]);
    assert_eq!(
        eval(&samples(&[4., 3., 2.]), "rsi", p.clone()).series["value"][2],
        Some(0.)
    );
    let kdj = eval(&flat, "kdj", p);
    let k = 50. + 50. / 3.;
    let d = 50. + (k - 50.) / 3.;
    approx(kdj.series["k"][3], k);
    approx(kdj.series["d"][3], d);
    approx(kdj.series["j"][3], 3. * k - 2. * d);
    assert_eq!(kdj.series["j"][4], None);
    approx(kdj.series["k"][6], k - k / 3.);
}

#[test]
fn macd_matches_vendor_seed_and_custom_parameters_are_isolated() {
    let bars = samples(&[10., 12., 11., 8., 18.]);
    let d = eval(&bars, "macd", json!({}));
    let a = eval(&bars, "macd", json!({"fast":2,"slow":5,"signal":3}));
    assert_ne!(d.series["dif"], a.series["dif"]);
    let (mut fast, mut slow, mut dea) = (10., 10., 0.);
    for (i, b) in bars.iter().enumerate() {
        fast += 2. / 13. * (b.close - fast);
        slow += 2. / 27. * (b.close - slow);
        let dif = fast - slow;
        dea += 2. / 10. * (dif - dea);
        assert_eq!(d.series["dif"][i], Some(dif));
        assert_eq!(d.series["dea"][i], Some(dea));
        assert_eq!(d.series["hist"][i], Some(2. * (dif - dea)));
    }
}

#[test]
fn vwap_requires_utc_origin_and_positive_volume() {
    let mut bars = samples(&[100., 110.]);
    bars[1].volume = 3.;
    bars.push(candle(24, 130.));
    let result = eval(&bars, "vwap", json!({}));
    assert_eq!(result.series["value"], [100., 107.5, 130.].map(Some));
    assert_eq!(eval(&bars[1..2], "vwap", json!({})).series["value"], [None]);
    bars[0].volume = 0.;
    assert_eq!(
        eval(&bars, "vwap", json!({})).series["value"][..2],
        [None, Some(110.)]
    );
    for id in ["vwap", "vpvr"] {
        assert!(Calculator::new(Interval::Hour, false, id, &json!({})).is_err());
    }
    assert!(Calculator::new(Interval::Day, true, "vwap", &json!({})).is_err());
}

#[test]
fn vpvr_conserves_volume_and_clamps_flat_bars_to_one_bin() {
    let mut bars = samples(&[10., 10., 11., 12., 12.]);
    bars[1].low = 10.;
    bars[1].high = 12.;
    bars[1].volume = 4.;
    bars[3].volume = 0.;
    let p = json!({"bins":2});
    let profile = |start, end| {
        calculate(
            &bars,
            Interval::Hour,
            true,
            &[],
            Some((start, end)),
            "vpvr",
            &p,
        )
        .unwrap()
    };
    let tied = profile(1, 2);
    assert_eq!(tied.poc, Some(0));
    assert_eq!(tied.profile[0].volume, 2.);
    // Fractional bin widths must not move a tie to a later bin.
    let thirds = eval(&bars[1..2], "vpvr", json!({"bins":3}));
    assert_eq!(thirds.poc, Some(0));
    assert!(thirds.profile.iter().all(|bin| bin.volume == 4. / 3.));
    let active = profile(1, 4);
    assert_eq!(active.profile[1].volume, 3.);
    assert_eq!(active.poc, Some(1));
    assert_eq!(profile(3, 4).poc, None);
    assert_eq!(profile(4, 5).profile.len(), 1);
    for bins in [2, 17, 40, 200] {
        let result = eval(&bars, "vpvr", json!({"bins":bins}));
        approx(Some(result.profile.iter().map(|b| b.volume).sum()), 7.);
    }
}

#[test]
fn strict_extremes_activate_only_at_confirmation_and_expire_at_strict_close() {
    let params = json!({"left":2,"right":2});
    let rows = samples(&[9., 10., 12., 11., 10., 12., 13.]);
    let swing = eval(&rows, "swing", params.clone());
    assert_eq!(
        swing.series["resistance"],
        [None, None, None, None, Some(12.), Some(12.), None]
    );
    assert_eq!(swing.anchors[0].time, 2 * HOUR);
    assert_eq!(swing.anchors[0].confirmed, 4 * HOUR);
    let opposite = eval(
        &samples(&[11., 10., 8., 9., 10., 8., 7.]),
        "swing",
        params.clone(),
    );
    assert_eq!(
        opposite.series["support"],
        [None, None, None, None, Some(8.), Some(8.), None]
    );
    let ties = eval(&samples(&[9., 10., 12., 12., 10., 10.]), "swing", params);
    assert!(ties.series["resistance"].iter().all(Option::is_none));
}

#[test]
fn old_resistance_is_preserved_on_the_preceding_row_even_when_replaced() {
    let params = json!({"left":1,"right":1});
    let mut rows = samples(&[9., 12., 10., 11., 13.]);
    rows[3].high = 14.;
    let s = eval(&rows, "swing", params.clone());
    assert_eq!(s.series["resistance"][3..], [Some(12.), Some(14.)]);
    let reclaim = eval(&samples(&[9., 14., 10., 12., 11., 13.]), "swing", params);
    assert_eq!(reclaim.series["resistance"][4..], [Some(12.), Some(14.)]);
}

#[test]
fn channel_lags_until_ready_zones_use_outer_edge_and_own_settings() {
    let rows = samples(&[98., 100., 98., 100.1, 98., 100.05, 100.1, 100.2]);
    let channel = eval(&rows, "channel", json!({"window":2}));
    assert_eq!(
        channel.series["resistance"][..4],
        [None, Some(100.), Some(100.), Some(100.1)]
    );
    let params = json!({"left":1,"right":1});
    let zone = eval(&rows, "zone", params);
    assert_eq!(
        zone.series["resistance"],
        [
            None,
            None,
            None,
            None,
            Some(100.1),
            Some(100.1),
            Some(100.1),
            None
        ]
    );
    assert_eq!(zone.series["resistanceInner"][4], Some(100.));
    for p in [
        json!({"tolerance":0.01,"left":1,"right":1}),
        json!({"touches":3,"left":1,"right":1}),
    ] {
        assert!(eval(&rows, "zone", p).series["resistance"]
            .iter()
            .all(Option::is_none));
    }
}

#[test]
fn trend_extrapolates_from_extreme_times_until_close_crosses_projection() {
    let rows = samples(&[98., 100., 95., 96., 97., 98., 105., 99., 107., 109., 105.]);
    let r = eval(&rows, "trend", json!({"left":1,"right":1}));
    assert!(r.series["resistance"][..7].iter().all(Option::is_none));
    assert_eq!(
        r.series["resistance"][7..10],
        [Some(106.), Some(107.), None]
    );
}

#[test]
fn pivots_need_yesterday_not_a_partial_or_stale_day() {
    let mut day = candle(0, 100.);
    day.high = 110.;
    day.low = 90.;
    let bars = [
        candle(23, 97.),
        candle(24, 97.),
        candle(47, 199.),
        candle(72, 99.),
    ];
    let p = calculate(
        &bars,
        Interval::Hour,
        false,
        &[day],
        None,
        "pivot",
        &json!({}),
    )
    .unwrap();
    for (key, level) in [("pivot", 100.), ("resistance", 110.), ("support", 90.)] {
        assert_eq!(p.series[key], [None, Some(level), Some(level), None]);
    }
    for interval in [Interval::Week, Interval::Month] {
        assert!(Calculator::new(interval, true, "pivot", &json!({})).is_err());
    }
}

#[test]
fn checkpoint_replay_across_800_and_restart_is_identical_to_batch() {
    let bars: Vec<_> = (0..1013)
        .map(|i| {
            let mut c = candle(i, 100. + ((i * i + 3 * i) % 31) as f64 * 0.16);
            c.high += 0.18;
            c.low -= 0.22;
            c.volume = 1. + (i % 11) as f64;
            c
        })
        .collect();
    let mut shared = Shared::default();
    for id in [
        "ma",
        "ema",
        "atr",
        "boll",
        "macd",
        "kdj",
        "supertrend",
        "rsi",
        "vwap",
        "swing",
        "trend",
        "channel",
        "zone",
    ] {
        let expected = eval(&bars, id, json!({}));
        let mut calc = Calculator::new(Interval::Hour, true, id, &json!({})).unwrap();
        for (i, bar) in bars.iter().enumerate() {
            if i == 800 {
                calc = serde_json::from_slice(&serde_json::to_vec(&calc).unwrap()).unwrap();
                assert!(calc.append(&bars[..800], &[]).unwrap().series.is_empty());
            }
            let out = calc
                .append_shared(&mut shared, std::slice::from_ref(bar), &[])
                .unwrap();
            for (key, column) in &expected.series {
                assert_eq!(column[i], out.series[key][0], "{id} {key} {i}");
            }
        }
    }
}

#[test]
fn gaps_reset_history_and_bad_pages_do_not_consume_prefix() {
    let rows = samples(&[1., 2., 3., 4., 5., 6., 7.]);
    let mut c = Calculator::new(Interval::Hour, true, "ema", &json!({"period":2})).unwrap();
    let mut bad = rows.clone();
    bad[5].high = f64::NAN;
    assert!(c.append(&bad, &[]).is_err());
    assert_eq!(
        c.append(&rows[..3], &[]).unwrap().series["value"],
        [None, Some(1.5), Some(2.5)]
    );
    assert_eq!(
        c.append(&rows[4..], &[]).unwrap().series["value"],
        [None, Some(5.5), Some(6.5)]
    );
}
