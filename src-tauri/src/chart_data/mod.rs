//! Public chart identities and OHLC data, isolated from order and alert subscriptions.
mod catalog;
mod history;

use crate::{
    candles::HourlyHistory,
    interval::Interval,
    okx::perpetual::{parse_key, Basis},
    store::{Exchange, Pair},
};
pub(crate) use catalog::Catalog;
pub use history::decode_mark;
pub(crate) use history::{fetch_mark, with_volume};

pub type ChartHistory = HourlyHistory<Option<f64>>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MarketKey<'a> {
    Spot(Exchange, &'a str),
    OkxMark(&'a str),
    OkxLast(&'a str),
}

impl<'a> MarketKey<'a> {
    /// Check exact watchlist ownership before using any client-provided identifier.
    pub fn for_pair(pair: &Pair, symbol: &'a str) -> Result<Self, String> {
        let suffix = match pair.exchange {
            Exchange::Binance => "USDT",
            Exchange::Okx => "-USDT",
        };
        if pair.quote != "USDT"
            || pair.base.is_empty()
            || pair.symbol.strip_suffix(suffix) != Some(pair.base.as_str())
        {
            return Err("自选交易对与计价单位不匹配".into());
        }
        if pair.symbol == symbol {
            return Ok(Self::Spot(pair.exchange, symbol));
        }
        let (basis, id) = parse_key(symbol).ok_or("无效的图表来源")?;
        if id.strip_suffix("-USDT-SWAP") != Some(pair.base.as_str()) {
            return Err("自选交易对与永续合约不匹配".into());
        }
        Ok(match basis {
            Basis::Mark => Self::OkxMark(id),
            Basis::Last => Self::OkxLast(id),
        })
    }

    pub fn instrument(self) -> &'a str {
        match self {
            Self::Spot(_, id) | Self::OkxLast(id) | Self::OkxMark(id) => id,
        }
    }

    pub fn channel(self, interval: Interval) -> String {
        let prefix = if self.mark() {
            "mark-price-candle"
        } else {
            "candle"
        };
        format!("{prefix}{}", interval.okx_bar())
    }

    pub fn mark(self) -> bool {
        matches!(self, Self::OkxMark(_))
    }

    #[cfg(debug_assertions)]
    pub fn demo_scale(self) -> f64 {
        let scale = if self.instrument().starts_with("SHIB") {
            1e-7
        } else {
            1.
        };
        scale
            * match self {
                Self::Spot(_, _) => 1.,
                Self::OkxMark(_) => 1.1,
                Self::OkxLast(_) => 1.2,
            }
    }
}

#[cfg(test)]
mod tests;
