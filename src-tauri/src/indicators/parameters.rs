use super::{
    averages::{Average, Range},
    momentum::{Kdj, Macd, Rsi},
    support::{Levels, Method},
    volatility::Volatility,
    Engine,
};
use serde_json::Value;

pub(super) fn engine(id: &str, params: &Value) -> Result<Engine, String> {
    let mut map = params.as_object().ok_or("指标参数应为对象")?.clone();
    let mut number = |name: &str, default: f64, min: f64, max: f64, integral: bool| {
        let value = match map.remove(name) {
            Some(v) => v.as_f64().ok_or_else(|| format!("{name} 必须是数字"))?,
            None => default,
        };
        if !(min..=max).contains(&value) || (integral && value.fract() != 0.) {
            return Err(format!(
                "{name} 应在 {min} 至 {max} 之间{}",
                if integral { "且为整数" } else { "" }
            ));
        }
        Ok(value)
    };
    macro_rules! int {
        ($name:literal, $def:literal, $min:literal, $max:literal) => {
            number($name, $def as f64, $min as f64, $max as f64, true)? as usize
        };
    }
    let result = match id {
        "ma" => Engine::Average(Average::simple(int!("period", 7, 1, 500))),
        "ema" => Engine::Average(Average::exponential(int!("period", 7, 1, 500))),
        "boll" => Engine::Average(Average::boll(
            int!("period", 20, 1, 500),
            number("multiplier", 2., 0.01, 100., false)?,
        )),
        "atr" => Engine::Volatility(Volatility::new(int!("period", 14, 1, 500), None)),
        "supertrend" => Engine::Volatility(Volatility::new(
            int!("period", 10, 1, 500),
            Some(number("multiplier", 3., 0.01, 100., false)?),
        )),
        "rsi" => Engine::Rsi(Rsi::new(int!("period", 14, 1, 500))),
        "macd" => {
            let fast = int!("fast", 12, 1, 500);
            let slow = int!("slow", 26, 1, 500);
            if fast >= slow {
                return Err("快线周期必须小于慢线周期".into());
            }
            Engine::Macd(Macd::new(fast, slow, int!("signal", 9, 1, 500)))
        }
        "kdj" => Engine::Kdj(Kdj::new(
            int!("period", 9, 1, 500),
            int!("k", 3, 1, 100),
            int!("d", 3, 1, 100),
        )),
        "vwap" => Engine::Vwap(Default::default()),
        "vpvr" => Engine::Profile(int!("bins", 24, 2, 200)),
        "pivot" => Engine::Pivot,
        "channel" => Engine::Channel(Range::new(int!("window", 20, 1, 500))),
        "swing" | "zone" | "trend" => {
            let style = match id {
                "swing" => Method::Swing,
                "trend" => Method::Trend,
                _ => Method::Zone {
                    tolerance: number("tolerance", 0.2, 0.001, 100., false)? / 100.,
                    touches: int!("touches", 2, 2, 100),
                },
            };
            Engine::Levels(Levels::new(
                int!("left", 5, 1, 100),
                int!("right", 5, 1, 100),
                style,
            ))
        }
        _ => return Err("未知指标".into()),
    };
    if let Some(name) = map.keys().next() {
        return Err(format!("无法识别的指标参数 {name}"));
    }
    Ok(result)
}
