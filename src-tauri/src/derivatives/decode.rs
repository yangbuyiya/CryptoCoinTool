//! Normalize the approved V5 fields at the network boundary. Missing values stay null.
use crypto_coin_tool::{chart_data::decode_mark, interval::Interval};
use serde_json::{json, Value};

use super::rest::Kind;

fn number(field: &Value) -> Option<f64> {
    field
        .as_str()?
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
}

fn quantity(field: &Value) -> Option<f64> {
    number(field).filter(|n| *n >= 0.)
}

pub(super) fn valid_time(ts: u64) -> bool {
    // V5 returns Unix milliseconds, not seconds or microseconds.
    (1_000_000_000_000..10_000_000_000_000).contains(&ts)
}

fn time(field: &Value) -> Option<u64> {
    field.as_str()?.parse().ok().filter(|ts| valid_time(*ts))
}

fn oi(ts: u64, contracts: &Value, coins: &Value, dollars: &Value) -> Value {
    json!({"ts":ts, "oi":quantity(contracts), "oiCcy":quantity(coins), "oiUsd":quantity(dollars)})
}

fn exact_swap(row: &Value, id: &str) -> bool {
    row["instType"] == "SWAP" && row["instId"] == id
}

/// Primary timestamp used by OKX's *exclusive* paging cursor. For candles this is
/// the open, even when the last bar is still unconfirmed and must not be shown.
pub(super) fn cursor(kind: Kind, row: &Value, id: &str) -> Option<u64> {
    match kind {
        Kind::Oi | Kind::Funding if exact_swap(row, id) => time(&row["ts"]),
        Kind::FundingHistory if exact_swap(row, id) => time(&row["fundingTime"]),
        Kind::OiHistory | Kind::Ratio | Kind::Marks => time(&row[0]),
        _ => None,
    }
}

pub(super) fn sample(kind: Kind, row: &Value, raw: u64, step: u64) -> Option<(u64, Value)> {
    if matches!(kind, Kind::OiHistory | Kind::Ratio) && raw % step != 0 {
        return None;
    }
    let value = match kind {
        Kind::Oi => oi(raw, &row["oi"], &row["oiCcy"], &row["oiUsd"]),
        // Rubik revises a bucket until the next boundary. Never expose its
        // final value at the bucket's opening timestamp on a historical chart.
        Kind::OiHistory => return Some((raw + step, oi(raw + step, &row[1], &row[2], &row[3]))),
        Kind::Ratio => {
            return Some((
                raw + step,
                json!({"ts":raw + step,"ratio":quantity(&row[1])}),
            ))
        }
        Kind::Funding => {
            let state = row["settState"]
                .as_str()
                .filter(|s| matches!(*s, "settled" | "processing"));
            json!({"ts":raw,"fundingRate":number(&row["fundingRate"]),
                "fundingTime":time(&row["fundingTime"]), "nextFundingTime":time(&row["nextFundingTime"]),
                "settState":state, "settFundingRate":number(&row["settFundingRate"])})
        }
        Kind::FundingHistory => json!({"ts":raw,"realizedRate":number(&row["realizedRate"])}),
        Kind::Marks => {
            let (bar, closed) = decode_mark(row.as_array()?, Interval::Five).ok()?;
            if !closed {
                return None;
            }
            let end = raw + 300_000;
            return Some((
                end,
                json!({"ts":end,"open":bar.open,"high":bar.high,"low":bar.low,"close":bar.close}),
            ));
        }
    };
    Some((raw, value))
}

pub(super) fn channel(frame: &Value) -> bool {
    frame["arg"]["channel"] == "liquidation-orders" && frame["arg"]["instType"] == "SWAP"
}

fn detail(d: &Value) -> Option<Value> {
    let ts = time(&d["ts"])?;
    let price = number(&d["bkPx"]).filter(|n| *n > 0.)?;
    let size = number(&d["sz"]).filter(|n| *n > 0.)?;
    let side = match (d["posSide"].as_str(), d["side"].as_str()) {
        (Some("long"), Some("sell")) => "long",
        (Some("short"), Some("buy")) => "short",
        _ => "unknown",
    };
    Some(json!({"ts":ts, "price":price, "size":size, "side":side}))
}

/// Do not deduplicate individual trades by timestamp. A single push can contain
/// several identical details and multiple instruments.
pub(super) fn liquidations(frame: &Value, id: &str) -> Vec<Value> {
    if !channel(frame) {
        return vec![];
    }
    frame["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| exact_swap(item, id))
        .filter_map(|item| item["details"].as_array())
        .flatten()
        .filter_map(detail)
        .collect()
}
