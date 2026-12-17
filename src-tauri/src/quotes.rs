use crate::{
    market::{Connection, Quote},
    store::{Exchange, Pair},
};
use rust_decimal::Decimal;
use serde::Serialize;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub exchange: Exchange,
    pub symbol: String,
    pub base: String,
    pub price: Option<String>,
    pub change: Option<String>,
    pub negative: bool,
    pub stale: bool,
    pub time_ms: Option<u64>,
    pub connection: Connection,
    /// 走势线缓存（最近 48 个价格点），仅在非默认展示模式下填充。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spark: Option<Vec<f64>>,
}

pub fn rows(
    watchlist: &[Pair],
    quotes: &HashMap<String, Quote>,
    now: u64,
    connection: impl Fn(Exchange) -> Connection,
) -> Vec<Row> {
    watchlist
        .iter()
        .map(|pair| {
            let quote = quotes.get(&pair.symbol);
            let change = quote.and_then(|q| q.change);
            Row {
                exchange: pair.exchange,
                symbol: pair.symbol.clone(),
                base: pair.base.clone(),
                price: quote.map(|q| format_price(q.price)),
                change: change.map(|value| format!("{value:+.2}%")),
                negative: change.is_some_and(|value| value < Decimal::ZERO),
                stale: quote.is_some_and(|q| !q.fresh_at(now)),
                time_ms: quote.map(|q| q.time_ms),
                connection: connection(pair.exchange),
                spark: None,
            }
        })
        .collect()
}

pub fn summary(rows: &[Row], app_title: &str) -> String {
    let Some(first) = rows.first() else {
        return app_title.into();
    };
    let mut text = first.base.clone();
    if first.exchange == Exchange::Okx {
        text.push_str(" · OKX");
    }
    if let Some(price) = &first.price {
        text.push(' ');
        text.push_str(price);
        if let Some(change) = &first.change {
            text.push(' ');
            text.push_str(change);
        }
        if first.stale {
            text.push_str(" · 已过期");
        }
    } else {
        text.push_str(" · 等待报价");
    }
    text
}

pub fn format_price(price: Decimal) -> String {
    let text = price.normalize().to_string();
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let mut formatted = String::with_capacity(text.len() + 4);
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            formatted.push(',');
        }
        formatted.push(digit);
    }
    formatted.push('.');
    formatted.push_str(fraction);
    if fraction.len() < 2 {
        formatted.push_str(&"00"[fraction.len()..]);
    }
    formatted
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{market::MAX_QUOTE_AGE_MS, watchlist::demo_catalog};

    #[test]
    fn tracks_first_pair_and_quote_age_without_losing_small_prices() {
        let pairs = demo_catalog();
        let selected = [pairs[4].clone(), pairs[0].clone()];
        let q = Quote {
            symbol: "SHIBUSDT".into(),
            price: Decimal::new(123, 7),
            change: Some(Decimal::new(25, 1)),
            time_ms: 1_000,
        };
        let quotes = HashMap::from([(q.symbol.clone(), q)]);
        assert_eq!(
            summary(
                &rows(&selected, &quotes, 1_000, |_| Connection::Live),
                "App"
            ),
            "SHIB 0.0000123 +2.50%"
        );
        assert_eq!(
            summary(
                &rows(&selected, &quotes, 1_001 + MAX_QUOTE_AGE_MS, |_| {
                    Connection::Offline
                }),
                "App"
            ),
            "SHIB 0.0000123 +2.50% · 已过期"
        );
        assert_eq!(
            summary(
                &rows(&selected[1..], &quotes, 1_000, |_| Connection::Live),
                "App"
            ),
            "BTC · 等待报价"
        );
        assert_eq!(summary(&[], "App"), "App");
        assert_eq!(format_price(Decimal::new(6_845_020, 2)), "68,450.20");
    }
}
