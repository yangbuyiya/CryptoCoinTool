use crate::{
    market::Quote,
    store::{Config, Rule, RuleKind, RuleStatus, Trigger},
};
use rust_decimal::Decimal;
use serde::Deserialize;

pub fn parse_target(text: &str) -> Result<Decimal, String> {
    let target = Decimal::from_str_exact(text.trim()).map_err(|_| "请输入有效的目标价")?;
    if target <= Decimal::ZERO {
        return Err("目标价必须大于零".into());
    }
    Ok(target)
}

pub fn matches(kind: RuleKind, target: Decimal, quote: &Quote, now: u64) -> bool {
    quote.fresh_at(now)
        && match kind {
            RuleKind::Buy => quote.price <= target,
            RuleKind::TakeProfit => quote.price >= target,
        }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Edit {
    Add {
        symbol: String,
        kind: RuleKind,
        target: String,
    },
    Update {
        id: u64,
        kind: RuleKind,
        target: String,
    },
    SetEnabled {
        id: u64,
        enabled: bool,
    },
    Delete {
        id: u64,
    },
}

pub fn apply(config: &mut Config, edit: Edit) -> Result<Option<u64>, String> {
    match edit {
        Edit::Add {
            symbol,
            kind,
            target,
        } => {
            let pair = config
                .watchlist
                .iter()
                .find(|pair| pair.symbol == symbol)
                .ok_or("请先将交易对加入自选")?
                .clone();
            let target = parse_target(&target)?;
            let id = config.next_rule_id;
            config.next_rule_id = id.checked_add(1).ok_or("提醒数量已达上限")?;
            config.rules.push(Rule {
                id,
                pair,
                kind,
                target,
                status: RuleStatus::Enabled,
            });
            return Ok(Some(id));
        }
        Edit::Update { id, kind, target } => {
            let rule = find_rule(config, id)?;
            rule.kind = kind;
            rule.target = parse_target(&target)?;
            return Ok(Some(id));
        }
        Edit::SetEnabled { id, enabled } => {
            let rule = config
                .rules
                .iter()
                .find(|rule| rule.id == id)
                .ok_or("找不到该规则")?;
            if enabled && !config.watchlist.contains(&rule.pair) {
                return Err("请先将交易对加入自选".into());
            }
            find_rule(config, id)?.status = if enabled {
                RuleStatus::Enabled
            } else {
                RuleStatus::Paused
            };
            if enabled {
                return Ok(Some(id));
            }
        }
        Edit::Delete { id } => {
            let index = config
                .rules
                .iter()
                .position(|rule| rule.id == id)
                .ok_or("找不到该规则")?;
            config.rules.remove(index);
        }
    }
    Ok(None)
}

pub fn record_matches(
    config: &mut Config,
    quote: &Quote,
    now: u64,
    recovered: bool,
    only_rule: Option<u64>,
) -> Vec<Trigger> {
    let Some(pair) = config
        .watchlist
        .iter()
        .find(|pair| pair.symbol == quote.symbol)
    else {
        return Vec::new();
    };
    let mut triggered = Vec::new();
    for rule in &mut config.rules {
        if rule.pair != *pair
            || rule.status != RuleStatus::Enabled
            || only_rule.is_some_and(|id| id != rule.id)
            || !matches(rule.kind, rule.target, quote, now)
        {
            continue;
        }
        rule.status = RuleStatus::Triggered;
        triggered.push(Trigger {
            rule_id: rule.id,
            pair: rule.pair.clone(),
            kind: rule.kind,
            target: rule.target,
            price: quote.price,
            time_ms: now,
            recovered,
        });
    }
    if !triggered.is_empty() {
        config.history.extend(triggered.iter().cloned());
        let excess = config.history.len().saturating_sub(100);
        config.history.drain(..excess);
    }
    triggered
}

fn find_rule(config: &mut Config, id: u64) -> Result<&mut Rule, String> {
    config
        .rules
        .iter_mut()
        .find(|rule| rule.id == id)
        .ok_or_else(|| "找不到该规则".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{market::MAX_QUOTE_AGE_MS, watchlist::demo_catalog};

    #[test]
    fn uses_exact_inclusive_thresholds_for_each_tier_and_fresh_quotes_only() {
        let quote = Quote {
            symbol: "BTCUSDT".into(),
            price: Decimal::new(64900, 0),
            change: None,
            time_ms: 1000,
        };
        assert!(matches(
            RuleKind::Buy,
            parse_target("65000").unwrap(),
            &quote,
            1000
        ));
        assert!(matches(
            RuleKind::Buy,
            parse_target("64900").unwrap(),
            &quote,
            1000
        ));
        assert!(matches(
            RuleKind::TakeProfit,
            parse_target("64900").unwrap(),
            &quote,
            1000
        ));
        assert!(!matches(
            RuleKind::TakeProfit,
            parse_target("64900.00000001").unwrap(),
            &quote,
            1000
        ));
        assert!(!matches(
            RuleKind::Buy,
            parse_target("65000").unwrap(),
            &quote,
            1001 + MAX_QUOTE_AGE_MS
        ));
        assert!(matches(
            RuleKind::Buy,
            parse_target("65000").unwrap(),
            &quote,
            1000
        ));
        assert!(parse_target("0").is_err());
        assert!(parse_target("-100.10").is_err());
    }

    #[test]
    fn edits_two_rules_independently() {
        let mut config = Config {
            watchlist: vec![demo_catalog()[0].clone()],
            ..Default::default()
        };
        for (kind, price) in [(RuleKind::Buy, "65000"), (RuleKind::TakeProfit, "72000")] {
            apply(
                &mut config,
                Edit::Add {
                    symbol: "BTCUSDT".into(),
                    kind,
                    target: price.into(),
                },
            )
            .unwrap();
        }
        apply(
            &mut config,
            Edit::Update {
                id: 2,
                kind: RuleKind::TakeProfit,
                target: "75000".into(),
            },
        )
        .unwrap();
        apply(
            &mut config,
            Edit::SetEnabled {
                id: 1,
                enabled: false,
            },
        )
        .unwrap();
        assert_eq!(config.rules[0].status, RuleStatus::Paused);
        assert_eq!(config.rules[1].target, Decimal::new(75000, 0));
        apply(&mut config, Edit::Delete { id: 1 }).unwrap();
        assert_eq!(config.rules[0].id, 2);
    }

    #[test]
    fn records_each_crossed_tier_once_and_recovers_after_restart() {
        use crate::store::Store;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let mut store = Store::open(file.clone()).unwrap();
        store
            .edit(|config| {
                config.watchlist.push(demo_catalog()[0].clone());
                for target in ["65000", "62000"] {
                    apply(
                        config,
                        Edit::Add {
                            symbol: "BTCUSDT".into(),
                            kind: RuleKind::Buy,
                            target: target.into(),
                        },
                    )?;
                }
                Ok(())
            })
            .unwrap();
        let quote = Quote {
            symbol: "BTCUSDT".into(),
            price: Decimal::new(61900, 0),
            change: None,
            time_ms: 1000,
        };
        assert_eq!(
            store
                .edit(|c| Ok(record_matches(c, &quote, 1000, true, None)))
                .unwrap()
                .len(),
            2
        );
        assert!(store.config().history.iter().all(|record| record.recovered));
        drop(store);
        let mut restored = Store::open(file).unwrap();
        assert!(restored
            .edit(|c| Ok(record_matches(c, &quote, 1001, false, None)))
            .unwrap()
            .is_empty());
        assert_eq!(restored.config().history.len(), 2);
    }
}
