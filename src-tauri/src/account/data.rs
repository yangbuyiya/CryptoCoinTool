//! 从 OKX 快照逐项提取 UI 所需字段。透传上游完整响应会泄漏不需要的账户信息。
use super::client::ApiError;
use crypto_coin_tool::store::{Comparison, RuleKind, Side};
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::{json, Value};

type Result<T> = std::result::Result<T, ApiError>;

fn text<'a>(row: &'a Value, name: &str) -> &'a str {
    row[name].as_str().unwrap_or("")
}

fn required<'a>(row: &'a Value, name: &str) -> Result<&'a str> {
    let v = text(row, name);
    if v.trim().is_empty() {
        return Err(ApiError::Incomplete);
    }
    Ok(v)
}

fn amount(row: &Value, name: &str) -> Result<Decimal> {
    Decimal::from_str_exact(text(row, name)).map_err(|_| ApiError::Incomplete)
}

fn formatted(value: Decimal) -> String {
    value.normalize().to_string()
}

fn optional(row: &Value, name: &str) -> String {
    text(row, name)
        .parse::<Decimal>()
        .map(formatted)
        .unwrap_or_default()
}

fn percent(row: &Value, name: &str) -> String {
    text(row, name)
        .parse::<Decimal>()
        .ok()
        .and_then(|v| v.checked_mul(Decimal::ONE_HUNDRED))
        .map(formatted)
        .unwrap_or_default()
}

fn instrument<'a>(row: &'a Value, product: &str) -> Result<&'a str> {
    if text(row, "instType") != product {
        return Err(ApiError::Incomplete);
    }
    required(row, "instId")
}

pub(super) fn position(row: &Value, product: &str, summary: bool) -> Result<Option<Value>> {
    let size = amount(row, "pos")?;
    if size.is_zero() {
        return Ok(None);
    }
    let inst = instrument(row, product)?;
    let pos_id = required(row, "posId")?;
    let mode = required(row, "mgnMode")?;
    let side = required(row, "posSide")?;
    let direction = match side {
        "net" if size.is_sign_negative() => "short",
        "net" => "long",
        "long" | "short" => side,
        _ => return Err(ApiError::Incomplete),
    };
    let mut out = json!({
        "key": format!("{product}:{inst}:{pos_id}:{mode}:{side}"),
        "instId": inst,
        "direction": direction,
        "size": formatted(size.abs()),
        "upl": optional(row, "upl"),
        "ccy": text(row, "ccy"),
    });
    if !summary {
        out["mgnMode"] = mode.into();
        out["lever"] = optional(row, "lever").into();
        out["avgPx"] = optional(row, "avgPx").into();
        out["markPx"] = optional(row, "markPx").into();
        out["liqPx"] = optional(row, "liqPx").into();
        out["uplPercent"] = percent(row, "uplRatio").into();
    }
    Ok(Some(out))
}

fn price_basis(value: &str) -> &'static str {
    match value {
        "last" => "最新价",
        "mark" => "标记价",
        "index" => "指数价",
        _ => "触发价",
    }
}

fn execution(value: &str) -> String {
    match value {
        "-1" => "市价".to_owned(),
        "" => "委托价 —".to_owned(),
        value => format!("委托价 {value}"),
    }
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
enum OrderAction {
    OpenLong,
    CloseLong,
    OpenShort,
    CloseShort,
}

// 净持仓买入既可能开多，也可能平空。只有明确减仓时才能推断原仓位。
fn order_action(side: &str, pos_side: &str, closing_only: bool) -> Option<OrderAction> {
    match (side, pos_side) {
        ("buy", "long") if !closing_only => Some(OrderAction::OpenLong),
        ("sell", "short") if !closing_only => Some(OrderAction::OpenShort),
        ("sell", "long") => Some(OrderAction::CloseLong),
        ("buy", "short") => Some(OrderAction::CloseShort),
        ("sell", "net") if closing_only => Some(OrderAction::CloseLong),
        ("buy", "net") if closing_only => Some(OrderAction::CloseShort),
        _ => None,
    }
}

// 账户页和图表共享一次方向、触发依据和执行条件解析。图表不反解展示文案。
#[derive(Serialize)]
struct Plan {
    category: &'static str,
    price: String,
    label: String,
}

// 一条附带计划可同时具有多种触发条件。分批止盈还需保留各自的张数。
fn stops(row: &Value, attached: bool, position: Option<Side>) -> Vec<Plan> {
    let mut plans = Vec::new();
    let qty = optional(row, "sz");
    let size = if attached && !qty.is_empty() {
        format!(" {qty} 张")
    } else {
        String::new()
    };
    let direction = match position {
        Some(Side::Long) => "多仓",
        Some(Side::Short) => "空仓",
        None => "",
    };
    for (prefix, label, kind) in [
        ("tp", "止盈", RuleKind::TakeProfit),
        ("sl", "止损", RuleKind::StopLoss),
    ] {
        let price = optional(row, &format!("{prefix}TriggerPx"));
        let ratio = percent(row, &format!("{prefix}TriggerRatio"));
        let basis = price_basis(text(row, &format!("{prefix}TriggerPxType")));
        let order = optional(row, &format!("{prefix}OrdPx"));
        let condition = if !price.is_empty() {
            let comparison = match position.map(|side| side.comparison(kind)) {
                Some(Comparison::AtOrAbove) => "≥ ",
                Some(Comparison::AtOrBelow) => "≤ ",
                None => "",
            };
            format!(" · {basis} {comparison}{price}")
        } else if !ratio.is_empty() {
            format!(" · {basis} · 触发比例 {ratio}%")
        } else if !order.is_empty() {
            String::new()
        } else {
            continue;
        };
        plans.push(Plan {
            category: prefix,
            price,
            label: format!(
                "{direction}{label}{size}{condition} · {}",
                execution(&order)
            ),
        });
    }
    let mut trailing = vec![];
    for (name, label) in [
        ("activePx", "激活价"),
        ("moveTriggerPx", "触发价"),
        ("callbackSpread", "回调价距"),
    ] {
        let price = optional(row, name);
        if !price.is_empty() {
            trailing.push(format!("{label} {price}"));
        }
    }
    let ratio = percent(row, "callbackRatio");
    if !ratio.is_empty() {
        trailing.push(format!("回调比例 {ratio}%"));
    }
    if !trailing.is_empty() {
        plans.push(Plan {
            category: "orders",
            price: String::new(),
            label: format!("移动止盈止损{size} · {}", trailing.join(" · ")),
        });
    }
    plans
}

fn plans(row: &Value, algo: bool, kind: &str, action: Option<OrderAction>) -> Result<Vec<Plan>> {
    let attached = match &row["attachAlgoOrds"] {
        Value::Array(orders) => orders.as_slice(),
        Value::Null => &[],
        _ => return Err(ApiError::Incomplete),
    };
    let mut plans = Vec::new();
    // 附带止盈止损保护主单开出的仓位。单独提交的止盈止损还可用于追涨开多、
    // 追跌开空，只有明确平仓时才套用仓位的止盈止损方向。
    // https://www.okx.com/zh-hans/help/xi-strategy-order-types
    let opened = match action {
        Some(OrderAction::OpenLong) => Some(Side::Long),
        Some(OrderAction::OpenShort) => Some(Side::Short),
        _ => None,
    };
    if algo && kind == "trigger" {
        let price = formatted(amount(row, "triggerPx")?);
        let basis = price_basis(text(row, "triggerPxType"));
        let execution = execution(&optional(row, "ordPx"));
        plans.push(Plan {
            category: "orders",
            label: format!("计划委托 · {basis} {price} · {execution}"),
            price,
        });
    } else if algo {
        let closed = match (kind, action) {
            ("conditional" | "oco", Some(OrderAction::CloseLong)) => Some(Side::Long),
            ("conditional" | "oco", Some(OrderAction::CloseShort)) => Some(Side::Short),
            _ => None,
        };
        plans = stops(row, false, closed);
    } else if attached.is_empty() {
        // 部分普通委托仅在顶层提供附带止盈止损。
        plans = stops(row, false, opened);
    }
    for entry in attached {
        let lines = stops(entry, true, opened);
        if lines.is_empty() {
            return Err(ApiError::Incomplete);
        }
        for mut line in lines {
            if algo {
                line.label = format!("附带 · {}", line.label);
            }
            plans.push(line);
        }
    }
    Ok(plans)
}

pub(super) fn check_order<'a>(
    row: &'a Value,
    product: &str,
    types: Option<&str>,
) -> Result<&'a str> {
    let algo = types.is_some();
    let id = required(row, if algo { "algoId" } else { "ordId" })?;
    instrument(row, product)?;
    let kind = required(row, "ordType")?;
    let state = required(row, "state")?;
    let side = required(row, "side")?;
    let pos_side = required(row, "posSide")?;
    if !matches!(side, "buy" | "sell") || !matches!(pos_side, "net" | "long" | "short") {
        return Err(ApiError::Incomplete);
    }
    if let Some(types) = types {
        if !types.split(',').any(|v| v == kind) || !matches!(state, "live" | "pause") {
            return Err(ApiError::Incomplete);
        }
    } else if !matches!(state, "live" | "partially_filled") {
        return Err(ApiError::Incomplete);
    }

    Ok(id)
}

pub(super) fn order<'a>(
    row: &'a Value,
    product: &str,
    types: Option<&str>,
) -> Result<(&'a str, Value)> {
    map_order(row, product, types, false)
}

pub(super) fn map_order<'a>(
    row: &'a Value,
    product: &str,
    types: Option<&str>,
    chart: bool,
) -> Result<(&'a str, Value)> {
    let id = check_order(row, product, types)?;
    let algo = types.is_some();
    let inst = text(row, "instId");
    let side = text(row, "side");
    let pos_side = text(row, "posSide");
    let kind = text(row, "ordType");
    let state = text(row, "state");
    let all = algo && optional(row, "closeFraction") == "1";
    let size = if all { None } else { Some(amount(row, "sz")?) };
    if size.is_some_and(|sz| sz <= Decimal::ZERO) {
        return Err(ApiError::Incomplete);
    }
    let reduce = row["reduceOnly"]
        .as_bool()
        .or_else(|| text(row, "reduceOnly").parse().ok());
    let action = order_action(side, pos_side, all || reduce == Some(true));
    let mut out = json!({
        "key": id,
        "instId": inst,
        "side": side,
        "posSide": pos_side,
        "ordType": kind,
        "state": state,
        "size": size.map(formatted).unwrap_or_default(),
        "reduceOnly": reduce,
        "cTime": text(row, "cTime"),
    });
    let plans = plans(row, algo, kind, action)?;
    if chart {
        out["plans"] = json!(plans);
        out["mgnMode"] = text(row, "tdMode").into();
    } else {
        out["plans"] = json!(plans.into_iter().map(|plan| plan.label).collect::<Vec<_>>());
    }
    if let Some(action) = action {
        out["action"] = json!(action);
    }
    if algo {
        out["closeAll"] = all.into();
    } else {
        let filled = amount(row, "accFillSz")?;
        let remaining = size
            .and_then(|sz| sz.checked_sub(filled))
            .ok_or(ApiError::Incomplete)?;
        if filled.is_sign_negative() || remaining.is_sign_negative() {
            return Err(ApiError::Incomplete);
        }
        out["px"] = optional(row, "px").into();
        out["filled"] = formatted(filled).into();
        out["remaining"] = formatted(remaining).into();
    }
    Ok((id, out))
}
