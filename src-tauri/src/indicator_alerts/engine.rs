//! Rules never consume a chart event. Only the scheduler may advance a checkpoint.
use crypto_coin_tool::{
    candles::Candle,
    indicators::{Calculator, Output},
    interval::Interval,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    pub owner: String,
    pub symbol: String,
    pub interval: Interval,
    pub version: u32,
    pub kind: String,
    pub up: bool,
    pub params: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    fast: Calculator,
    slow: Option<Calculator>,
    previous: Option<f64>,
    price: f64,
    pub close: u64,
}

impl Condition {
    pub fn start(&self) -> Result<State, String> {
        if self.version != 1 {
            return Err("不支持的指标版本".into());
        }
        let make = |params: &Value| Calculator::new(self.interval, false, &self.kind, params);
        let (fast, slow) = match self.kind.as_str() {
            "supertrend" | "swing" | "zone" | "trend" | "channel" => (make(&self.params)?, None),
            "ma" | "ema" => {
                let period = |k: &str| self.params[k].as_u64().ok_or("均线周期必须为正整数");
                let (a, b) = (period("fast")?, period("slow")?);
                if a >= b || self.params.as_object().map(|p| p.len()) != Some(2) {
                    return Err("请选择两条不同周期的均线".into());
                }
                (
                    make(&json!({"period":a}))?,
                    Some(make(&json!({"period":b}))?),
                )
            }
            _ => return Err("未知的指标条件".into()),
        };
        Ok(State {
            fast,
            slow,
            previous: None,
            price: 0.,
            close: 0,
        })
    }
    pub fn label(&self) -> String {
        let dir = |up, down| if self.up { up } else { down };
        let event = match self.kind.as_str() {
            "ma" | "ema" => format!("{} {}", self.kind.to_uppercase(), dir("金叉", "死叉")),
            "supertrend" => format!("超级趋势{}", dir("翻多", "翻空")),
            other => format!(
                "{}{}",
                match other {
                    "swing" => "水平线",
                    "zone" => "区域",
                    "channel" => "动态线",
                    _ => "趋势线",
                },
                dir("突破阻力", "跌破支撑")
            ),
        };
        let source = if self.symbol.starts_with("okx:mark:") {
            "OKX 永续标记价"
        } else if self.symbol.starts_with("okx:last:") {
            "OKX 永续成交价"
        } else if self.symbol.contains('-') {
            "OKX 现货"
        } else {
            "Binance 现货"
        };
        format!(
            "{} · {} · {} · {}",
            self.symbol.rsplit(':').next().unwrap_or_default(),
            source,
            self.interval.name(),
            event
        )
    }
}
#[derive(Debug, Clone, Copy)]
pub struct Hit {
    pub time: u64,
    pub price: f64,
    pub level: Option<f64>,
}
fn cross(up: bool, old: f64, new: f64) -> bool {
    if up {
        old <= 0. && new > 0.
    } else {
        old >= 0. && new < 0.
    }
}
impl State {
    pub fn warming(&self) -> bool {
        self.previous.is_none()
    }
    fn compare(&mut self, c: &Condition, price: f64, value: Option<f64>) -> (bool, Option<f64>) {
        let last = self.previous;
        self.previous = value;
        let prior = std::mem::replace(&mut self.price, price);
        let Some(old) = last else {
            return (false, None);
        };
        match c.kind.as_str() {
            "ma" | "ema" | "supertrend" => (value.is_some_and(|new| cross(c.up, old, new)), None),
            _ => (cross(c.up, prior - old, price - old), Some(old)),
        }
    }
    pub fn apply(
        &mut self,
        c: &Condition,
        rows: &[Candle],
        seed: bool,
    ) -> Result<Option<Hit>, String> {
        let start = rows.partition_point(|b| b.time * 1000 < self.close);
        let bars = &rows[start..];
        if bars.is_empty() {
            return Ok(None);
        }
        if (self.close != 0 && bars[0].time * 1000 != self.close)
            || bars
                .windows(2)
                .any(|w| c.interval.shift(w[0].time * 1000, 1) != Some(w[1].time * 1000))
        {
            return Err("缺少连续收盘样本".into());
        }
        let values = self.fast.append(bars, &[])?;
        let slow = self
            .slow
            .as_mut()
            .map(|calc| calc.append(bars, &[]))
            .transpose()?;
        for (i, b) in bars.iter().enumerate() {
            let at = |out: &Output, k: &str| {
                out.series
                    .get(k)
                    .and_then(|line| line.get(i))
                    .copied()
                    .flatten()
            };
            let v = match c.kind.as_str() {
                "ma" | "ema" => at(&values, "value")
                    .zip(slow.as_ref().and_then(|s| at(s, "value")))
                    .map(|(f, s)| f - s),
                "supertrend" => at(&values, "direction"),
                _ => at(&values, if c.up { "resistance" } else { "support" }),
            };
            let (matched, level) = self.compare(c, b.close, v);
            self.close = c.interval.shift(b.time * 1000, 1).ok_or("收盘时刻无效")?;
            if matched && !seed {
                return Ok(Some(Hit {
                    time: self.close,
                    price: b.close,
                    level,
                }));
            }
        }
        Ok(None)
    }
}
