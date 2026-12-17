//! Revalue from the last private snapshot, never from a previous local estimate.
//! https://www.okx.com/zh-hans/help/ii-mark-price-and-last-price
use futures_util::{stream, StreamExt};
use rust_decimal::Decimal;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

#[derive(Clone, Default)]
pub(super) struct Pricing {
    site: String,
    contracts: HashMap<String, Contract>,
    last_batch: Option<Instant>,
}

#[derive(Clone)]
struct Contract {
    inverse: bool,
    face: Decimal,
    settle: String,
}

fn amount(row: &Value, field: &str) -> Option<Decimal> {
    Decimal::from_str_exact(row[field].as_str()?).ok()
}

fn positive(row: &Value, field: &str) -> Option<Decimal> {
    amount(row, field).filter(|v| *v > Decimal::ZERO)
}

fn display(value: Decimal) -> Value {
    value.round_dp(16).normalize().to_string().into()
}

fn instrument(row: &Value) -> Option<(&str, &str)> {
    let id = row["instId"].as_str()?;
    let (_, suffix) = id.rsplit_once('-')?;
    let kind = row["instType"].as_str()?;
    match kind {
        "SWAP" if suffix == "SWAP" => Some((kind, id)),
        "FUTURES" if suffix.len() == 6 && suffix.bytes().all(|b| b.is_ascii_digit()) => {
            Some((kind, id))
        }
        _ => None,
    }
}

impl Contract {
    fn from_row(row: &Value, settle: &str) -> Option<Self> {
        let (_, id) = instrument(row)?;
        let (base, family) = id.split_once('-')?;
        // USD_UM contracts are linear even though they share a USD index with inverses.
        let quote = family.split(['-', '_']).next()?;
        if base.is_empty() || quote.is_empty() || base == quote {
            return None;
        }
        let unit = row["ctValCcy"].as_str()?;
        let inverse = match row["ctType"].as_str()? {
            "linear" if unit == base && settle == quote => false,
            "inverse" if unit == quote && settle == base => true,
            _ => return None,
        };
        let face = positive(row, "ctVal")?.checked_mul(positive(row, "ctMult")?)?;
        (face > Decimal::ZERO).then(|| Self {
            inverse,
            face,
            settle: settle.into(),
        })
    }

    fn signed_exposure(&self, raw: &Value) -> Option<Decimal> {
        let size = amount(raw, "pos").filter(|d| !d.is_zero())?;
        let signed = match raw["posSide"].as_str()? {
            "net" => size,
            "long" => size.abs(),
            "short" => -size.abs(),
            _ => return None,
        };
        signed.checked_mul(self.face)
    }

    fn opening_margin(&self, raw: &Value, exposure: Decimal, upl: Decimal) -> Option<Decimal> {
        // Use the exchange's own denominator. Current IMR and isolated margin
        // can change with the mark or manual top-ups and are not substitutes.
        let ratio = amount(raw, "uplRatio")?;
        if !upl.is_zero() {
            return upl.checked_div(ratio).filter(|v| *v > Decimal::ZERO);
        }
        if !ratio.is_zero() {
            return None;
        }
        if let (Some(last), Some(rate)) = (amount(raw, "uplLastPx"), amount(raw, "uplRatioLastPx"))
        {
            if let Some(margin) = last.checked_div(rate).filter(|v| *v > Decimal::ZERO) {
                return Some(margin);
            }
        }
        // At break-even both UPL and ratio may be zero. Only derive margin
        // when the contract, average open price and leverage are all known.
        let avg = positive(raw, "avgPx")?;
        let notional = if self.inverse {
            exposure.abs().checked_div(avg)?
        } else {
            exposure.abs().checked_mul(avg)?
        };
        notional.checked_div(positive(raw, "lever")?)
    }
}

impl Pricing {
    fn missing<'a>(&self, raw: &'a Value) -> Option<(&'a str, &'a str)> {
        let (kind, id) = instrument(raw)?;
        let settle = raw["ccy"].as_str()?;
        if settle.is_empty()
            || amount(raw, "pos")?.is_zero()
            || self.contracts.contains_key(id)
            || Contract::from_row(raw, settle).is_some()
        {
            return None;
        }
        Some((kind, id))
    }

    pub(super) fn needs_prepare(&self, positions: &[Value]) -> bool {
        positions.iter().any(|row| self.missing(row).is_some())
    }

    pub(super) async fn prepare(&mut self, site: &str, positions: &[Value]) {
        if site != self.site {
            *self = Self {
                site: site.to_owned(),
                ..Self::default()
            };
        }
        if cfg!(test)
            || (cfg!(debug_assertions)
                && std::env::var_os("CRYPTO_COIN_TOOL_DEMO_ACCOUNT").is_some())
            || self
                .last_batch
                .is_some_and(|t| t.elapsed() < Duration::from_secs(2))
        {
            return;
        }
        let host = match site {
            "global" => "openapi.okx.com",
            "us" => "us.okx.com",
            "eea" => "eea.okx.com",
            _ => return,
        };
        let needed: HashSet<_> = positions
            .iter()
            .filter_map(|raw| self.missing(raw))
            .map(|(kind, id)| (kind.to_owned(), id.to_owned()))
            .collect();
        if needed.is_empty() {
            return;
        }
        // A separate public client cannot attach private headers. Only product
        // identifiers leave this module. Bound fan-out below OKX's 20/2s limit.
        let Ok(http) = reqwest::Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .build()
        else {
            return;
        };
        let url = format!("https://{host}/api/v5/public/instruments");
        let requests = stream::iter(needed.into_iter().take(16))
            .map(|(kind, id)| {
                let request = http
                    .get(&url)
                    .query(&[("instType", &kind), ("instId", &id)]);
                async move {
                    let response = request.send().await.ok()?;
                    if !response.status().is_success() {
                        return None;
                    }
                    let data = response.json::<Value>().await.ok()?;
                    if data["code"] != "0" {
                        return None;
                    }
                    let [row] = data["data"].as_array()?.as_slice() else {
                        return None;
                    };
                    if instrument(row)? != (kind.as_str(), id.as_str()) {
                        return None;
                    }
                    Some((id, Contract::from_row(row, row["settleCcy"].as_str()?)?))
                }
            })
            .buffer_unordered(4);
        tokio::pin!(requests);
        let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
        while let Ok(Some(result)) = tokio::time::timeout_at(deadline, requests.next()).await {
            if let Some((id, details)) = result {
                self.contracts.insert(id, details);
            }
        }
        self.last_batch = Some(Instant::now());
    }

    pub(super) fn revalue(&self, raw: &Value, mark: &Value) -> Option<Value> {
        let (kind, id) = instrument(raw)?;
        if mark["instId"] != id || mark.get("instType").is_some_and(|v| v != kind) {
            return None;
        }
        let ts = mark["ts"].as_str()?.parse::<u64>().ok()?;
        if ts == 0
            || ["pTime", "uTime"].iter().any(|key| {
                raw[*key]
                    .as_str()
                    .and_then(|v| v.parse::<u64>().ok())
                    .is_some_and(|t| ts < t)
            })
        {
            return None;
        }
        let old = positive(raw, "markPx")?;
        let new = positive(mark, "markPx")?;
        let upl = amount(raw, "upl")?;
        let settle = raw["ccy"].as_str()?;
        let inline = Contract::from_row(raw, settle);
        let contract = inline.as_ref().or_else(|| self.contracts.get(id))?;
        if contract.settle != settle {
            return None;
        }
        let exposure = contract.signed_exposure(raw)?;
        if new == old {
            return Some(raw.clone());
        }
        // Inverse delta = exposure * (1/old - 1/new). Subtract first to
        // avoid loss of precision when two prices are very close.
        let delta = exposure.checked_mul(new.checked_sub(old)?)?;
        let delta = if contract.inverse {
            delta.checked_div(old)?.checked_div(new)?
        } else {
            delta
        };
        let next = upl.checked_add(delta)?;
        let ratio = contract
            .opening_margin(raw, exposure, upl)
            .and_then(|m| next.checked_div(m));
        let mut valued = raw.clone();
        valued["markPx"] = mark["markPx"].clone();
        valued["upl"] = display(next);
        valued["uplRatio"] = ratio.map_or_else(|| Value::String(String::new()), display);
        Some(valued)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn linear() -> Value {
        json!({
            "instType":"SWAP", "instId":"BTC-USDT-SWAP",
            "ctType":"linear", "ctVal":"0.01", "ctValCcy":"BTC", "ctMult":"1",
            "posSide":"long", "pos":"2", "ccy":"USDT", "markPx":"65000",
            "upl":"12.345", "uplRatio":"0.12345", "uTime":"99", "pTime":"101"
        })
    }

    fn inverse() -> Value {
        json!({
            "instType":"FUTURES", "instId":"BTC-USD-270326",
            "ctType":"inverse", "ctVal":"100", "ctValCcy":"USD", "ctMult":"1",
            "posSide":"net", "pos":"-2", "ccy":"BTC", "markPx":"50000",
            "upl":"-0.0005", "uplRatio":"-0.05"
        })
    }

    fn mark(raw: &Value, price: &str) -> Value {
        json!({"instId":raw["instId"], "instType":raw["instType"], "markPx":price, "ts":"102"})
    }

    #[test]
    fn mark_movements_use_the_exchange_baseline_and_do_not_mutate_it() {
        let raw = linear();
        let pricing = Pricing::default();
        let up = pricing.revalue(&raw, &mark(&raw, "65100")).unwrap();
        assert_eq!(up["upl"], "14.345");
        assert_eq!(up["uplRatio"], "0.14345");
        assert_eq!(up["markPx"], "65100");
        let down = pricing.revalue(&raw, &mark(&raw, "64000")).unwrap();
        assert_eq!(down["upl"], "-7.655");
        assert_eq!(down["uplRatio"], "-0.07655");
        assert_eq!(pricing.revalue(&raw, &mark(&raw, "65000")).unwrap(), raw);
        assert_eq!(raw, linear());
    }

    #[test]
    fn hedged_and_net_positions_obey_direction_and_fractional_contract_sizes() {
        let pricing = Pricing::default();
        for (side, size, expected) in [
            ("long", "0.5", "14.845"),
            ("net", "0.5", "14.845"),
            ("short", "0.5", "9.845"),
            ("net", "-0.5", "9.845"),
        ] {
            let mut raw = linear();
            raw["posSide"] = side.into();
            raw["pos"] = size.into();
            raw["ctMult"] = "5".into();
            let valued = pricing.revalue(&raw, &mark(&raw, "65100")).unwrap();
            assert_eq!(valued["upl"], expected);
        }
    }

    #[test]
    fn inverse_futures_use_reciprocal_prices_and_coin_settlement() {
        let raw = inverse();
        let result = Pricing::default()
            .revalue(&raw, &mark(&raw, "40000"))
            .unwrap();
        assert_eq!(result["upl"], "0.0005");
        assert_eq!(result["uplRatio"], "0.05");
        assert_eq!(result["ccy"], "BTC");
    }

    #[test]
    fn break_even_uses_last_price_ratio_or_known_opening_leverage() {
        let pricing = Pricing::default();
        for (mut raw, price, expected) in [(inverse(), "40000", "1.25"), (linear(), "71500", "0.5")]
        {
            raw["upl"] = "0".into();
            raw["uplRatio"] = "0".into();
            raw["avgPx"] = raw["markPx"].clone();
            let tick = mark(&raw, price);
            assert_eq!(pricing.revalue(&raw, &tick).unwrap()["uplRatio"], "");
            raw["lever"] = "5".into();
            assert_eq!(pricing.revalue(&raw, &tick).unwrap()["uplRatio"], expected);
            raw["uplLastPx"] = "2".into();
            raw["uplRatioLastPx"] = "0.5".into();
            let valued = pricing.revalue(&raw, &tick).unwrap();
            assert_eq!(
                amount(&valued, "uplRatio"),
                amount(&valued, "upl")
                    .unwrap()
                    .checked_div(Decimal::from(4))
            );
        }
    }

    #[test]
    fn absent_or_inconsistent_margin_never_displays_an_old_ratio() {
        let mut raw = linear();
        for ratio in ["", "0", "-0.1"] {
            raw["uplRatio"] = ratio.into();
            let valued = Pricing::default()
                .revalue(&raw, &mark(&raw, "65100"))
                .unwrap();
            assert_eq!(valued["upl"], "14.345");
            assert_eq!(valued["uplRatio"], "");
        }
    }

    #[test]
    fn rejects_bad_marks_missing_specs_wrong_currencies_and_overflow() {
        let pricing = Pricing::default();
        let raw = linear();
        let tick = mark(&raw, "65100");
        for (key, val) in [
            ("instId", "ETH-USDT-SWAP"),
            ("instType", "FUTURES"),
            ("markPx", "0"),
            ("markPx", "NaN"),
            ("ts", "100"),
            ("ts", ""),
        ] {
            let mut bad = tick.clone();
            bad[key] = val.into();
            assert!(pricing.revalue(&raw, &bad).is_none());
        }
        for (key, val) in [
            ("pos", "0"),
            ("posSide", ""),
            ("ctVal", ""),
            ("ctValCcy", "USDT"),
            ("ccy", "BTC"),
            ("ctMult", "0"),
            ("ctType", ""),
            ("markPx", "0"),
            ("upl", ""),
            ("uTime", "103"),
        ] {
            let mut bad = raw.clone();
            bad[key] = val.into();
            assert!(pricing.revalue(&bad, &tick).is_none());
        }
        let mut huge = raw.clone();
        huge["pos"] = Decimal::MAX.to_string().into();
        assert!(pricing.revalue(&huge, &mark(&huge, "65200")).is_none());
    }

    #[tokio::test]
    async fn public_specs_are_cached_for_active_instruments_only_and_tests_stay_offline() {
        let mut pricing = Pricing::default();
        let mut raw = linear();
        raw["instId"] = "BTC-USD_UM-270326".into();
        raw["instType"] = "FUTURES".into();
        raw["ccy"] = "USD".into();
        let contract = Contract::from_row(&raw, "USD").unwrap();
        assert!(!pricing.needs_prepare(&[raw.clone()]));
        raw.as_object_mut().unwrap().remove("ctVal");
        let mut closed = raw.clone();
        closed["pos"] = "0".into();
        let mut spot = raw.clone();
        spot["instType"] = "SPOT".into();
        assert!(!pricing.needs_prepare(&[closed, spot]));
        let positions = vec![raw.clone()];
        let task = tokio::spawn(async move {
            pricing.prepare("global", &positions).await;
            pricing
        });
        let mut pricing = task.await.unwrap();
        assert!(pricing.needs_prepare(&[raw.clone()]));
        let tick = mark(&raw, "65100");
        assert!(pricing.revalue(&raw, &tick).is_none());
        pricing
            .contracts
            .insert("BTC-USD_UM-270326".into(), contract);
        assert!(!pricing.needs_prepare(&[raw.clone()]));
        assert_eq!(pricing.revalue(&raw, &tick).unwrap()["upl"], "14.345");
        raw["ccy"] = "BTC".into();
        assert!(pricing.revalue(&raw, &tick).is_none());
    }
}
