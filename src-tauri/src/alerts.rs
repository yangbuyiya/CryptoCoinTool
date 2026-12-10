use crate::{
    market::Quote,
    store::{Config, Rule, RuleKind, RuleStatus, Store, Trigger},
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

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
            RuleKind::Buy | RuleKind::StopLoss => quote.price <= target,
            RuleKind::TakeProfit => quote.price >= target,
        }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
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

#[derive(Default)]
pub struct Submissions {
    sequence: u64,
    pending: Option<(u64, Edit, Option<Rule>)>,
    completed: Option<(u64, Edit)>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum Submission {
    Saved,
    Confirm { token: u64, price: String },
}

impl Submissions {
    pub fn submit(
        &mut self,
        store: &mut Store,
        edit: Edit,
        confirmation: Option<u64>,
        quote: impl FnOnce(&str) -> Option<Quote>,
        now: u64,
    ) -> Result<(Submission, Vec<Trigger>), String> {
        let current = match &edit {
            Edit::Add { .. } => None,
            Edit::Update { id, .. } | Edit::SetEnabled { id, .. } | Edit::Delete { id } => {
                store.config().rules.iter().find(|r| r.id == *id).cloned()
            }
        };
        if let Some(token) = confirmation {
            if self
                .completed
                .as_ref()
                .is_some_and(|(done, input)| *done == token && input == &edit)
            {
                return Ok((Submission::Saved, vec![]));
            }
            if !self.pending.as_ref().is_some_and(|(asked, input, base)| {
                *asked == token && input == &edit && base == &current
            }) {
                return Err("确认已失效，请重新检查此档位".into());
            }
        }
        let mut candidate = store.config().clone();
        let id = apply(&mut candidate, edit.clone())?;
        let trigger_quote = id
            .and_then(|id| candidate.rules.iter().find(|r| r.id == id))
            .filter(|r| r.status == RuleStatus::Enabled)
            .and_then(|r| quote(&r.pair.symbol).filter(|q| matches(r.kind, r.target, q, now)));
        if let Some(q) = &trigger_quote {
            if confirmation.is_none() {
                let token = match &self.pending {
                    Some((token, input, base)) if input == &edit && base == &current => *token,
                    _ => {
                        self.sequence = self
                            .sequence
                            .checked_add(1)
                            .ok_or("需要重新打开提醒编辑器")?;
                        self.pending = Some((self.sequence, edit, current));
                        self.sequence
                    }
                };
                return Ok((
                    Submission::Confirm {
                        token,
                        price: crate::quotes::format_price(q.price),
                    },
                    vec![],
                ));
            }
        }
        let records = store.edit(|config| {
            *config = candidate;
            Ok(trigger_quote
                .map(|q| record_matches(config, &q, now, false, id))
                .unwrap_or_default())
        })?;
        self.pending = None;
        if let Some(token) = confirmation {
            self.completed = Some((token, edit));
        }
        Ok((Submission::Saved, records))
    }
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
                comparison: kind.default_comparison(),
                origin: None,
                target,
                status: RuleStatus::Enabled,
            });
            return Ok(Some(id));
        }
        Edit::Update { id, kind, target } => {
            let rule = find_rule(config, id)?;
            rule.kind = kind;
            rule.comparison = kind.default_comparison();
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
            comparison: rule.comparison,
            origin: rule.origin,
            target: rule.target,
            price: quote.price,
            time_ms: now,
            recovered,
            delivery: Some(crate::store::Delivery::Pending),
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
    fn confirms_latest_price_once_and_rechecks_stale_or_modified_input() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path().join("settings.json")).unwrap();
        store
            .edit(|c| {
                c.watchlist.push(demo_catalog()[1].clone());
                Ok(())
            })
            .unwrap();
        let mut submissions = Submissions::default();
        let add = Edit::Add {
            symbol: "ETHUSDT".into(),
            kind: RuleKind::Buy,
            target: "3100".into(),
        };
        let quote = |price, time_ms| {
            Some(Quote {
                symbol: "ETHUSDT".into(),
                price: Decimal::new(price, 2),
                change: None,
                time_ms,
            })
        };
        let submit = |s: &mut Submissions, st: &mut Store, input: Edit, token, price, time, now| {
            s.submit(st, input, token, |_| quote(price, time), now)
        };
        let token = |result| match result {
            Submission::Confirm { token, .. } => token,
            _ => panic!("expected confirmation"),
        };
        assert!(!matches(
            RuleKind::Buy,
            Decimal::from(3100),
            &quote(320000, 1000).unwrap(),
            1000
        ));
        let first = submit(
            &mut submissions,
            &mut store,
            add.clone(),
            None,
            304218,
            1000,
            1000,
        )
        .unwrap();
        let confirm = token(first.0);
        assert!(
            first.1.is_empty()
                && store.config().rules.is_empty()
                && store.config().history.is_empty()
        );
        let edited = Edit::Add {
            symbol: "ETHUSDT".into(),
            kind: RuleKind::Buy,
            target: "3200".into(),
        };
        assert!(submit(
            &mut submissions,
            &mut store,
            edited,
            Some(confirm),
            304218,
            1000,
            1000
        )
        .is_err());
        for count in [1, 0] {
            let out = submit(
                &mut submissions,
                &mut store,
                add.clone(),
                Some(confirm),
                310000,
                1000,
                1000,
            )
            .unwrap();
            assert_eq!(out.0, Submission::Saved);
            assert_eq!(out.1.len(), count);
        }
        assert_eq!(store.config().history.len(), 1);
        let enable = Edit::SetEnabled {
            id: 1,
            enabled: true,
        };
        let next = token(
            submit(
                &mut submissions,
                &mut store,
                enable.clone(),
                None,
                310000,
                1000,
                1000,
            )
            .unwrap()
            .0,
        );
        assert_eq!(store.config().rules[0].status, RuleStatus::Triggered);
        let saved = submit(
            &mut submissions,
            &mut store,
            enable,
            Some(next),
            310000,
            1000,
            1001 + MAX_QUOTE_AGE_MS,
        )
        .unwrap();
        assert!(saved.1.is_empty());
        assert_eq!(store.config().rules[0].status, RuleStatus::Enabled);
        let update = Edit::Update {
            id: 1,
            kind: RuleKind::Buy,
            target: "3200".into(),
        };
        let _ = token(
            submit(
                &mut submissions,
                &mut store,
                update,
                None,
                304218,
                1000,
                1000,
            )
            .unwrap()
            .0,
        );
        assert_eq!(store.config().rules[0].target, Decimal::from(3100));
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
