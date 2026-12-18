use super::*;
use serde_json::json;

const T: u64 = 1_800_000_000_000;

fn params() -> Params {
    Params {
        hours: 6,
        leverage: vec![10],
        mmr: 0.,
        half_life: 1.,
        step: 0.25,
    }
}

fn observation(time: u64, interest: f64) -> Sample {
    Sample {
        interest,
        mark: Mark {
            time,
            open: 100.,
            high: 100.,
            low: 100.,
            close: 100.,
            open_time: Some(time - STEP),
            confirmed: Some(true),
        },
    }
}

fn series(count: usize) -> (Vec<OpenInterest>, Vec<Mark>) {
    (0..count)
        .map(|i| {
            let t = T + i as u64 * STEP;
            let sample = observation(t, 100. + (i / 2) as f64);
            (
                OpenInterest {
                    time: t,
                    oi: Some(sample.interest),
                },
                sample.mark,
            )
        })
        .unzip()
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} and {b} differ");
}

#[test]
fn inputs_use_completed_milliseconds_and_oi_in_contracts_only() {
    let oi: Vec<OpenInterest> = serde_json::from_value(json!([
        {"ts":T, "oi":10.,"oiCcy":10.,"oiUsd":300.},
        {"ts":T+STEP, "oi":10.,"oiCcy":20.,"oiUsd":600.},
        {"ts":T+2*STEP, "oi":11.},
        {"ts":T+3*STEP, "oiUsd":500.}
    ]))
    .unwrap();
    let marks: Vec<Mark> = serde_json::from_value(json!([
        {"ts":T,"open":100.,"high":100.,"low":100.,"close":100.},
        {"ts":T+STEP,"open":100.,"high":100.,"low":100.,"close":100.,"volume":9.},
        {"ts":T+2*STEP,"open":100.,"high":100.,"low":100.,"close":100.},
        {"ts":T+3*STEP,"open":100.,"high":100.,"low":100.,"close":100.}
    ]))
    .unwrap();
    let params: Params = serde_json::from_value(json!({
        "hours":6,"leverage":[10], "mmr":0.0, "halfLife":6.0, "step":0.25
    }))
    .unwrap();
    let mut model = Model::default();
    let data = model
        .calculate(&oi, &marks, params, T + 3 * STEP + 5, || true)
        .unwrap();
    assert_eq!(data.cutoff, Some(T + 2 * STEP));
    assert_eq!(data.columns.len(), 3);
    assert!(data.columns[1].bins.is_empty());
    assert_eq!(data.gaps, 69);
    assert!(data.reason.is_some());
    let json = serde_json::to_value(data).unwrap();
    assert_eq!(json["columns"][2]["shortPeaks"], json!([1]));
    assert_eq!(json["columns"][2]["longPeaks"], json!([0]));
    assert_eq!(json["columns"][2]["bins"][0][2], 100.);
    assert_eq!(json["warmupGaps"], 73);
}

#[test]
fn maximum_lookback_replays_overlapping_pages_with_an_extra_baseline() {
    let mut p = params();
    p.hours = 48;
    let (mut oi, mut marks) = series(1153);
    // Only the very first change in warm-up is positive. It should still
    // contribute at age exactly H, then roll out on the next sample.
    for item in &mut oi[1..] {
        item.oi = Some(120.);
    }
    oi.reverse();
    marks.reverse();
    oi.extend_from_within(99..101);
    marks.extend_from_within(199..201);
    let mut model = Model::default();
    let data = model
        .calculate(&oi, &marks, p, T + 96 * HOUR, || true)
        .unwrap();
    assert_eq!(
        (data.columns.len(), data.gaps, data.warmup_gaps),
        (576, 0, 0)
    );
    assert_eq!(data.columns[0].time, T + 48 * HOUR + STEP);
    assert_eq!(data.columns[0].bins.len(), 2);
    assert!(data.columns[1].bins.is_empty());
    assert_eq!(data.reason, Some("暂无可估算分布"));
}

#[test]
fn unconfirmed_misaligned_or_invalid_rows_are_hard_gaps() {
    let (mut oi, mut marks) = series(10);
    marks[1].open_time = Some(marks[1].time);
    marks[2].low = f64::NAN;
    oi[3].oi = Some(-2.);
    oi[4].time += 1;
    oi[5].oi = Some(f64::INFINITY);
    marks[6].open = 101.;
    oi.push(OpenInterest {
        time: oi[7].time,
        oi: Some(99.),
    });
    marks[9].confirmed = Some(false);
    let mut model = Model::default();
    let data = model
        .calculate(&oi, &marks, params(), T + 9 * STEP, || true)
        .unwrap();
    assert_eq!(data.columns.len(), 2);
    assert_eq!(data.cutoff, Some(T + 8 * STEP));
    assert!(data.columns.iter().all(|c| c.bins.is_empty()));
    let empty = model
        .calculate(&[], &marks, params(), T + 9 * STEP, || true)
        .unwrap();
    assert_eq!(empty.cutoff, None);
    assert_eq!(empty.reason, Some("暂无可估算分布"));
}

#[test]
fn invalid_rates_leverage_and_non_finite_settings_are_rejected() {
    for mut p in [
        Params {
            leverage: vec![],
            ..params()
        },
        Params {
            leverage: vec![5, 5],
            ..params()
        },
        Params {
            leverage: vec![0],
            ..params()
        },
        Params {
            leverage: vec![99],
            ..params()
        },
        Params {
            leverage: vec![5, 100],
            mmr: 1.,
            ..params()
        },
        Params {
            mmr: 100.,
            ..params()
        },
        Params {
            mmr: f64::NAN,
            ..params()
        },
        Params {
            mmr: -1.,
            ..params()
        },
        Params {
            hours: 72,
            ..params()
        },
        Params {
            half_life: 0.,
            ..params()
        },
        Params {
            half_life: f64::INFINITY,
            ..params()
        },
        Params {
            step: -1.,
            ..params()
        },
    ] {
        assert!(p.validate().is_err());
    }
    let mut p = Params {
        leverage: vec![25, 5],
        mmr: 2.,
        ..params()
    };
    p.validate().unwrap();
    assert_eq!(p.leverage, vec![5, 25]);
    let (oi, marks) = series(1441);
    assert!(input::align(&oi, &marks, T, 48).is_err());
}

#[test]
fn new_scenarios_split_oi_equally_and_ignore_their_own_candle_range() {
    assert_eq!(score::levels(100., 10, 0.), [90., 110.]);
    let [long, short] = score::levels(100., 10, 0.005);
    near(long, 90. / 0.995);
    near(short, 110. / 1.005);
    let p = Params {
        leverage: vec![10, 25, 50],
        ..params()
    };
    let mut proj = Projection::default();
    proj.advance(Some(observation(T, 100.)), &p).unwrap();
    assert_eq!(proj.weight(), 0.);
    let mut next = observation(T + STEP, 130.);
    next.mark.low = 70.;
    next.mark.high = 130.;
    proj.advance(Some(next), &p).unwrap();
    near(proj.weight(), 30.);
    let col = proj.score(next, &p).unwrap();
    assert_eq!(col.bins.len(), 6);
    assert_eq!(col.long_peaks, vec![0, 1, 2]);
    assert_eq!(col.short_peaks, vec![3, 4, 5]);
    for b in col.bins {
        near(b[2] + b[3], 100.)
    }
}

#[test]
fn decay_shrink_zero_and_gap_reset_do_not_create_synthetic_exposure() {
    let mut proj = Projection::default();
    let p = params();
    proj.advance(Some(observation(T, 100.)), &p).unwrap();
    for i in 1..=13 {
        let interest = if i < 13 { 140. } else { 70. };
        proj.advance(Some(observation(T + i * STEP, interest)), &p)
            .unwrap();
    }
    near(proj.weight(), 10.);
    proj.advance(Some(observation(T + 14 * STEP, 0.)), &p)
        .unwrap();
    assert_eq!(proj.weight(), 0.);
    proj.advance(Some(observation(T + 15 * STEP, 20.)), &p)
        .unwrap();
    near(proj.weight(), 20.);
    proj.advance(None, &p).unwrap();
    proj.advance(Some(observation(T + 17 * STEP, 300.)), &p)
        .unwrap();
    assert_eq!(proj.weight(), 0.);
}

#[test]
fn touches_remove_each_side_inclusively_starting_at_the_next_sample() {
    for (low, high, n_long, n_short) in [
        (90., 109., 0, 1),
        (91., 110., 1, 0),
        (90., 110., 0, 0),
        (91., 109., 1, 1),
    ] {
        let mut proj = Projection::default();
        let p = params();
        proj.advance(Some(observation(T, 20.)), &p).unwrap();
        proj.advance(Some(observation(T + STEP, 40.)), &p).unwrap();
        let mut touch = observation(T + 2 * STEP, 40.);
        touch.mark.low = low;
        touch.mark.high = high;
        proj.advance(Some(touch), &p).unwrap();
        let col = proj.score(touch, &p).unwrap();
        assert_eq!(
            (col.long_peaks.len(), col.short_peaks.len()),
            (n_long, n_short)
        );
        near(
            proj.weight(),
            (n_long + n_short) as f64 * 10. * (-1f64 / 12.).exp2(),
        );
    }
}

#[test]
fn band_edges_belong_to_the_upper_bin_and_scores_share_a_common_maximum() {
    let step = 0.0025_f64.ln_1p();
    for k in [-5000, -1, 0, 1, 100, 5000] {
        let edge = (f64::from(k) * step).exp();
        assert_eq!(score::band(edge, step), k);
        assert_eq!(score::band(f64::from_bits(edge.to_bits() - 1), step), k - 1);
    }
    let p = params();
    let mut proj = Projection::default();
    proj.advance(Some(observation(T, 10.)), &p).unwrap();
    proj.advance(Some(observation(T + STEP, 20.)), &p).unwrap();
    let mut next = observation(T + 2 * STEP, 30.);
    next.mark.low = 90.;
    proj.advance(Some(next), &p).unwrap();
    let col = proj.score(next, &p).unwrap();
    assert_eq!(col.bins.len(), 2);
    let [lo, hi, long, _] = col.bins[0];
    assert!(lo <= 90. && hi > 90.);
    near(long, 100. / (1. + (-1f64 / 12.).exp2()));
    near(col.bins[1][3], 100.);
}

#[test]
fn a_future_append_preserves_history_and_equals_a_fresh_replay() {
    let (mut oi, mut marks) = series(151);
    for (i, mark) in marks.iter_mut().enumerate() {
        mark.close += (i % 10) as f64 * 0.22;
        mark.high = mark.close;
    }
    let p = Params {
        leverage: vec![10, 25, 50],
        mmr: 0.5,
        ..params()
    };
    let mut model = Model::default();
    let end = T + 144 * STEP;
    let initial = model
        .calculate(&oi, &marks, p.clone(), end, || true)
        .unwrap();
    let mut history = serde_json::to_value(initial.columns).unwrap();
    assert_eq!(initial.cutoff, Some(end));
    let future = end + 6 * STEP;
    let rows = input::align(&oi, &marks, future, p.hours).unwrap();
    assert_eq!(model.retained(&p, future, &rows, 72), 139);
    let append = model
        .calculate(&oi, &marks, p.clone(), future, || true)
        .unwrap();
    let mut fresh = Model::default();
    let replay = fresh
        .calculate(&oi, &marks, p.clone(), future, || true)
        .unwrap();
    assert_eq!(append.columns, replay.columns);
    assert_eq!(
        history.as_array_mut().unwrap()[6..],
        serde_json::to_value(append.columns)
            .unwrap()
            .as_array()
            .unwrap()[..66]
    );
    // A delayed correction in the warm-up segment invalidates all cached rows.
    oi[65].oi = None;
    let corrected = model
        .calculate(&oi, &marks, p.clone(), future, || true)
        .unwrap();
    let replay = fresh
        .calculate(&oi, &marks, p.clone(), future, || true)
        .unwrap();
    assert_eq!(corrected.warmup_gaps, 1);
    assert_eq!(corrected.columns, replay.columns);
    let changed = model
        .calculate(&oi, &marks, params(), future, || true)
        .unwrap();
    let mut reset = Model::default();
    let replay = reset
        .calculate(&oi, &marks, params(), future, || true)
        .unwrap();
    assert_eq!(changed.columns, replay.columns);
}

#[test]
fn aborting_a_revision_never_leaves_partial_columns_in_cache() {
    let (oi, marks) = series(150);
    let mut model = Model::default();
    model
        .calculate(&oi, &marks, params(), T + 144 * STEP, || true)
        .unwrap();
    let calls = std::cell::Cell::new(0);
    let cancelled = model.calculate(&oi, &marks, params(), T + 149 * STEP, || {
        calls.set(calls.get() + 1);
        calls.get() <= 2
    });
    assert!(cancelled.is_err());
    let end = T + 144 * STEP;
    let mut fresh = Model::default();
    assert_eq!(
        model
            .calculate(&oi, &marks, params(), end, || true)
            .unwrap()
            .columns,
        fresh
            .calculate(&oi, &marks, params(), end, || true)
            .unwrap()
            .columns
    );
}
