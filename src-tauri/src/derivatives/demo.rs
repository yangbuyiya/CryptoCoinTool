//! Deterministic local fixtures, compiled only in debug builds.
use super::rest::{Kind, Query};
use crypto_coin_tool::chart_data::MarketKey;
use serde_json::{json, Value};

const FUNDING: u64 = 4 * 3_600_000;

pub(super) fn history(id: &str, q: &Query, now: u64) -> Vec<Value> {
    if q.kind.snapshot() && q.cutoff < now {
        return vec![];
    }
    let scale = MarketKey::OkxMark(id).demo_scale();
    let step = if q.kind == Kind::FundingHistory {
        FUNDING
    } else {
        q.step
    };
    let end = q.cutoff - q.cutoff % step;
    (0..q.count as u64).rev().map(|n| {
        let ts = if q.kind.snapshot() {now} else {end - n * step};
        let phase = (ts / 300_000) as f64;
        let mark = |x:f64| (100. + (x/20.).sin() * 0.8 + (x/37.).cos()*0.4) * scale;
        match q.kind {
            Kind::Oi | Kind::OiHistory => {
                let oi = (10000. + 800. * (phase/9.).sin() + 200. * (phase/3.).cos()).round();
                json!({"ts":ts,"oi":oi,"oiCcy":oi*0.1,"oiUsd":oi*0.1*mark(phase)})
            }
            Kind::Ratio => json!({"ts":ts,"ratio":1. + (phase/16.).cos()*0.5}),
            Kind::Funding => {
                let next = now - now%FUNDING + FUNDING;
                json!({"ts":ts,"fundingRate":0.0001,"fundingTime":next,
                    "nextFundingTime":next+FUNDING,"settState":"settled","settFundingRate":-0.00005})
            }
            Kind::FundingHistory => json!({"ts":ts,"realizedRate":(phase / 50.).sin()*0.0002}),
            Kind::Marks => {
                let open = mark(phase - 1.);
                let close = mark(phase);
                json!({"ts":ts,"open":open,"close":close,"high":open.max(close)*1.001,"low":open.min(close)*0.999})
            }
        }
    }).collect()
}

pub(super) fn events(key: MarketKey<'_>, now: u64) -> Vec<Value> {
    let scale = key.demo_scale();
    let mid = (100. + (now / 3000) as f64 % 4. * 0.035) * scale;
    vec![
        json!({"ts":now-2, "price":mid-0.15*scale,"size":12.5,"side":"long"}),
        json!({"ts":now-1, "price":mid+0.1*scale,"size":8.2,"side":"short"}),
        json!({"ts":now, "price":mid,"size":1.,"side":"unknown"}),
    ]
}
