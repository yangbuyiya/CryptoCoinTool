use crate::{
    market::Quote,
    store::{
        AlertSource, Comparison, Config, Level, Origin, Rule, RuleKind, RuleStatus, Side, Store,
        Trigger,
    },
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

pub fn direction(
    kind: RuleKind,
    comparison: Option<Comparison>,
    origin: Option<Origin>,
) -> Result<Comparison, String> {
    let Some(origin) = origin else {
        let value = comparison.unwrap_or_else(|| kind.default_comparison());
        if kind == RuleKind::Buy && value != Comparison::AtOrBelow {
            return Err("买入提醒应使用 ≤".into());
        }
        return Ok(value);
    };
    let expected_kind = match origin.level {
        Level::Stop => RuleKind::StopLoss,
        Level::Tp1 | Level::Tp2 => RuleKind::TakeProfit,
    };
    let expected = origin.side.comparison(kind);
    if kind != expected_kind
        || comparison.is_some_and(|value| value != expected)
        || !origin.interval.valid_close(origin.closed_at_ms)
    {
        return Err("方案档位、收盘时间或比较方向不匹配".into());
    }
    Ok(expected)
}

pub fn validate_direction(
    kind: RuleKind,
    comparison: Option<Comparison>,
    origin: Option<Origin>,
    source: AlertSource,
    side: Option<Side>,
) -> Result<Comparison, String> {
    if kind == RuleKind::Buy && (!source.is_spot() || side.is_some()) {
        return Err("买入提醒仅适用于现货".into());
    }
    if let (Some(side), Some(origin)) = (side, origin) {
        if side != origin.side {
            return Err("方向与趋势方案不一致".into());
        }
    }
    let side = side.or(origin.map(|o| o.side));
    if !source.is_spot() && side.is_none() {
        return Err("永续提醒需要选择做多或做空".into());
    }
    let comparison = if let Some(side) = side {
        let expected = side.comparison(kind);
        if comparison.is_some_and(|value| value != expected) {
            return Err("止盈止损条件与多空方向不一致".into());
        }
        Some(expected)
    } else {
        comparison
    };
    direction(kind, comparison, origin)
}

pub fn matches(comparison: Comparison, target: Decimal, quote: &Quote, now: u64) -> bool {
    quote.fresh_at(now)
        && match comparison {
            Comparison::AtOrBelow => quote.price <= target,
            Comparison::AtOrAbove => quote.price >= target,
        }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Edit {
    Add {
        symbol: String,
        kind: RuleKind,
        source: Option<AlertSource>,
        side: Option<Side>,
        comparison: Option<Comparison>,
        origin: Option<Origin>,
        target: String,
    },
    Update {
        id: u64,
        kind: RuleKind,
        source: Option<AlertSource>,
        side: Option<Side>,
        comparison: Option<Comparison>,
        origin: Option<Origin>,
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

pub fn perpetual_keys(config: &Config) -> Vec<String> {
    config
        .rules
        .iter()
        .filter(|r| {
            r.status == RuleStatus::Enabled
                && !r.source.is_spot()
                && config.watchlist.contains(&r.pair)
        })
        .map(Rule::quote_key)
        .collect()
}

// Determine the required quote before awaiting I/O. Submission validates again
// against the current config so an intervening edit cannot use the wrong quote.
pub fn pending_price_key(config: &Config, edit: &Edit) -> Result<Option<String>, String> {
    let mut candidate = config.clone();
    let id = apply(&mut candidate, edit.clone())?;
    Ok(id
        .and_then(|id| candidate.rules.iter().find(|r| r.id == id))
        .filter(|r| r.status == RuleStatus::Enabled && !r.source.is_spot())
        .map(Rule::quote_key))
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
        let enabled = id
            .and_then(|id| candidate.rules.iter().find(|r| r.id == id))
            .filter(|r| r.status == RuleStatus::Enabled);
        let trigger_quote = if let Some(rule) = enabled {
            let key = rule.quote_key();
            let current = quote(&key).filter(|q| q.symbol == key && q.fresh_at(now));
            if current.is_none() && !rule.source.is_spot() {
                return Err("暂无有效的 OKX 永续价格，请稍后重试".into());
            }
            current.filter(|q| matches(rule.comparison, rule.target, q, now))
        } else {
            None
        };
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
            source,
            side,
            comparison,
            origin,
            target,
        } => {
            let pair = config
                .watchlist
                .iter()
                .find(|pair| pair.symbol == symbol)
                .ok_or("请先将交易对加入自选")?
                .clone();
            let target = parse_target(&target)?;
            let source = source.unwrap_or_default();
            let comparison = validate_direction(kind, comparison, origin, source, side)?;
            let id = config.next_rule_id;
            config.next_rule_id = id.checked_add(1).ok_or("提醒数量已达上限")?;
            config.rules.push(Rule {
                id,
                pair,
                kind,
                source,
                side: side.or(origin.map(|o| o.side)),
                comparison,
                origin,
                target,
                status: RuleStatus::Enabled,
            });
            return Ok(Some(id));
        }
        Edit::Update {
            id,
            kind,
            source,
            side,
            comparison,
            origin,
            target,
        } => {
            let rule = find_rule(config, id)?;
            let same_kind = rule.kind == kind;
            let origin = origin.or(if same_kind { rule.origin } else { None });
            let source = source.unwrap_or(if kind == RuleKind::Buy {
                AlertSource::Spot
            } else {
                rule.source
            });
            let side = side
                .or(origin.map(|o| o.side))
                .or(if kind == RuleKind::Buy {
                    None
                } else {
                    rule.side
                });
            let comparison =
                comparison.or((same_kind && side.is_none()).then_some(rule.comparison));
            let comparison = validate_direction(kind, comparison, origin, source, side)?;
            let target = parse_target(&target)?;
            rule.kind = kind;
            rule.source = source;
            rule.side = side;
            rule.comparison = comparison;
            rule.origin = origin;
            rule.target = target;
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
    let mut triggered = Vec::new();
    for rule in &mut config.rules {
        if rule.status != RuleStatus::Enabled
            || !rule.watches(&quote.symbol)
            || !config.watchlist.contains(&rule.pair)
            || only_rule.is_some_and(|id| id != rule.id)
            || !matches(rule.comparison, rule.target, quote, now)
        {
            continue;
        }
        rule.status = RuleStatus::Triggered;
        triggered.push(Trigger {
            rule_id: rule.id,
            pair: rule.pair.clone(),
            kind: rule.kind,
            comparison: rule.comparison,
            source: rule.source,
            side: rule.side,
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
mod perpetual_tests;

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
            Comparison::AtOrBelow,
            parse_target("65000").unwrap(),
            &quote,
            1000
        ));
        assert!(matches(
            Comparison::AtOrBelow,
            parse_target("64900").unwrap(),
            &quote,
            1000
        ));
        assert!(matches(
            Comparison::AtOrAbove,
            parse_target("64900").unwrap(),
            &quote,
            1000
        ));
        assert!(!matches(
            Comparison::AtOrAbove,
            parse_target("64900.00000001").unwrap(),
            &quote,
            1000
        ));
        assert!(!matches(
            Comparison::AtOrBelow,
            parse_target("65000").unwrap(),
            &quote,
            1001 + MAX_QUOTE_AGE_MS
        ));
        assert!(matches(
            Comparison::AtOrBelow,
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
            comparison: None,
            source: None,
            side: None,
            origin: None,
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
            Comparison::AtOrBelow,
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
            comparison: None,
            source: None,
            side: None,
            origin: None,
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
            comparison: None,
            source: None,
            side: None,
            origin: None,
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
                    comparison: None,
                    source: None,
                    side: None,
                    origin: None,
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
                comparison: None,
                source: None,
                side: None,
                origin: None,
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
                            comparison: None,
                            source: None,
                            side: None,
                            origin: None,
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

    #[test]
    fn plan_levels_compare_inclusively_and_two_short_targets_fire_once() {
        use crate::store::Interval;
        let make = |side, level| Origin {
            side,
            level,
            interval: Interval::Hour,
            closed_at_ms: 3_600_000,
        };
        let price = |p| Quote {
            symbol: "BTCUSDT".into(),
            price: Decimal::from(p),
            change: None,
            time_ms: 1000,
        };
        for (side, level, kind, expected, miss) in [
            (
                Side::Long,
                Level::Stop,
                RuleKind::StopLoss,
                Comparison::AtOrBelow,
                101,
            ),
            (
                Side::Long,
                Level::Tp1,
                RuleKind::TakeProfit,
                Comparison::AtOrAbove,
                99,
            ),
            (
                Side::Short,
                Level::Stop,
                RuleKind::StopLoss,
                Comparison::AtOrAbove,
                99,
            ),
            (
                Side::Short,
                Level::Tp2,
                RuleKind::TakeProfit,
                Comparison::AtOrBelow,
                101,
            ),
        ] {
            let cmp = direction(kind, None, Some(make(side, level))).unwrap();
            assert_eq!(cmp, expected);
            assert!(matches(cmp, 100.into(), &price(100), 1000));
            assert!(!matches(cmp, 100.into(), &price(miss), 1000));
        }
        let mut config = Config::default();
        config.watchlist.push(demo_catalog()[0].clone());
        for (kind, level, target) in [
            (RuleKind::TakeProfit, Level::Tp1, "98"),
            (RuleKind::TakeProfit, Level::Tp2, "95"),
            (RuleKind::StopLoss, Level::Stop, "104"),
        ] {
            apply(
                &mut config,
                Edit::Add {
                    symbol: "BTCUSDT".into(),
                    kind,
                    target: target.into(),
                    comparison: None,
                    source: None,
                    side: None,
                    origin: Some(make(Side::Short, level)),
                },
            )
            .unwrap();
        }
        assert!(record_matches(
            &mut config,
            &price(95),
            1001 + MAX_QUOTE_AGE_MS,
            false,
            None
        )
        .is_empty());
        let records = record_matches(&mut config, &price(95), 1000, true, None);
        assert_eq!(records.len(), 2);
        assert!(records
            .iter()
            .all(|r| r.price == 95.into() && r.recovered && r.comparison == Comparison::AtOrBelow));
        assert_eq!(records[1].origin.unwrap().level, Level::Tp2);
        assert!(record_matches(&mut config, &price(95), 1000, false, None).is_empty());
        assert_eq!(config.rules[2].status, RuleStatus::Enabled);
    }

    #[test]
    fn saved_plan_stop_keeps_original_target_after_recalc() {
        use crate::store::Interval;
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path().join("settings.json")).unwrap();
        store
            .edit(|c| {
                c.watchlist.push(demo_catalog()[0].clone());
                Ok(())
            })
            .unwrap();
        let mut submissions = Submissions::default();
        let stop = |target: &str, closed_at_ms| Edit::Add {
            symbol: "BTCUSDT".into(),
            kind: RuleKind::StopLoss,
            comparison: None,
            source: None,
            side: None,
            origin: Some(Origin {
                side: Side::Long,
                level: Level::Stop,
                interval: Interval::Hour,
                closed_at_ms,
            }),
            target: target.into(),
        };
        let quote = |price: i64| {
            Some(Quote {
                symbol: "BTCUSDT".into(),
                price: Decimal::from(price),
                change: None,
                time_ms: 1000,
            })
        };
        // 方案建议做多止损 3,000；保存时报价 3,050 未达标，直接进入监测。
        submissions
            .submit(
                &mut store,
                stop("3000", 3_600_000),
                None,
                |_| quote(3050),
                1000,
            )
            .unwrap();
        assert_eq!(store.config().rules.len(), 1);
        // 报价 2,980 触发一次，判定依据是保存时的 3,000 而非重算后的建议价。
        let records = store
            .edit(|c| Ok(record_matches(c, &quote(2980).unwrap(), 1001, false, None)))
            .unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].target, Decimal::from(3000));
        assert_eq!(records[0].comparison, Comparison::AtOrBelow);
        // 趋势重算给出 2,980：打开或刷新趋势页不写规则，再次点「设提醒」并保存才新增一档。
        submissions
            .submit(
                &mut store,
                stop("2980", 7_200_000),
                None,
                |_| quote(3000),
                1002,
            )
            .unwrap();
        assert_eq!(store.config().rules.len(), 2);
        assert_eq!(store.config().rules[0].target, Decimal::from(3000));
        assert_eq!(store.config().rules[0].status, RuleStatus::Triggered);
        assert_eq!(store.config().rules[1].target, Decimal::from(2980));
        assert_eq!(store.config().rules[1].status, RuleStatus::Enabled);
        // 新档按 2,980 判定并触发；原档保持已触发，不再重复通知。
        let again = store
            .edit(|c| Ok(record_matches(c, &quote(2975).unwrap(), 1003, false, None)))
            .unwrap();
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].target, Decimal::from(2980));
        assert_eq!(again[0].origin.unwrap().closed_at_ms, 7_200_000);
        assert_eq!(store.config().history.len(), 2);
        assert_eq!(store.config().history[0].target, Decimal::from(3000));
    }

    #[test]
    fn history_keeps_triggered_levels_when_rules_change() {
        use crate::store::Interval;
        let mut config = Config::default();
        config.watchlist.push(demo_catalog()[0].clone());
        let origin = |level| Origin {
            side: Side::Short,
            level,
            interval: Interval::Hour,
            closed_at_ms: 3_600_000,
        };
        for (kind, level, target) in [
            (RuleKind::TakeProfit, Level::Tp1, "98"),
            (RuleKind::StopLoss, Level::Stop, "104"),
        ] {
            apply(
                &mut config,
                Edit::Add {
                    symbol: "BTCUSDT".into(),
                    kind,
                    comparison: None,
                    source: None,
                    side: None,
                    origin: Some(origin(level)),
                    target: target.into(),
                },
            )
            .unwrap();
        }
        // 同一做空方案的两档使用相反的比较符：止盈 ≤，止损 ≥。
        assert_eq!(config.rules[0].comparison, Comparison::AtOrBelow);
        assert_eq!(config.rules[1].comparison, Comparison::AtOrAbove);
        let quote = |price: i64| Quote {
            symbol: "BTCUSDT".into(),
            price: Decimal::from(price),
            change: None,
            time_ms: 1000,
        };
        // 下跌到 95 只触发 ≤ 98 的止盈，上涨到 105 才触发 ≥ 104 的止损。
        let down = record_matches(&mut config, &quote(95), 1000, false, None);
        assert_eq!(down.len(), 1);
        assert_eq!(down[0].kind, RuleKind::TakeProfit);
        let up = record_matches(&mut config, &quote(105), 1001, false, None);
        assert_eq!(up.len(), 1);
        assert_eq!(up[0].kind, RuleKind::StopLoss);
        // 编辑原规则并删除另一条后，历史仍显示触发当时的档位、比较符与目标价。
        apply(
            &mut config,
            Edit::Update {
                id: 1,
                kind: RuleKind::Buy,
                comparison: None,
                source: None,
                side: None,
                origin: None,
                target: "50".into(),
            },
        )
        .unwrap();
        apply(&mut config, Edit::Delete { id: 2 }).unwrap();
        assert_eq!(config.history.len(), 2);
        let (tp, stop) = (&config.history[0], &config.history[1]);
        assert_eq!(
            (tp.kind, tp.comparison, tp.target),
            (
                RuleKind::TakeProfit,
                Comparison::AtOrBelow,
                Decimal::from(98)
            )
        );
        assert_eq!(tp.origin.unwrap().level, Level::Tp1);
        assert_eq!(
            (stop.kind, stop.comparison, stop.target),
            (
                RuleKind::StopLoss,
                Comparison::AtOrAbove,
                Decimal::from(104)
            )
        );
        assert_eq!(stop.origin.unwrap().level, Level::Stop);
        assert_eq!(config.rules.len(), 1);
        assert_eq!(config.rules[0].kind, RuleKind::Buy);
    }

    #[test]
    fn confirmation_binds_plan_side_level_and_comparison() {
        use crate::store::Interval;
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path().join("settings.json")).unwrap();
        store
            .edit(|c| {
                c.watchlist.push(demo_catalog()[0].clone());
                Ok(())
            })
            .unwrap();
        let mut submissions = Submissions::default();
        let quote = |_: &str| {
            Some(Quote {
                symbol: "BTCUSDT".into(),
                price: 98.into(),
                change: None,
                time_ms: 1000,
            })
        };
        let draft = |side, level| Edit::Add {
            symbol: "BTCUSDT".into(),
            kind: RuleKind::TakeProfit,
            target: "98".into(),
            comparison: None,
            source: None,
            side: None,
            origin: Some(Origin {
                side,
                level,
                interval: Interval::Hour,
                closed_at_ms: 3_600_000,
            }),
        };
        let input = draft(Side::Short, Level::Tp1);
        let (Submission::Confirm { token, .. }, _) = submissions
            .submit(&mut store, input.clone(), None, quote, 1000)
            .unwrap()
        else {
            panic!()
        };
        assert!(submissions
            .submit(
                &mut store,
                draft(Side::Long, Level::Tp1),
                Some(token),
                quote,
                1000
            )
            .is_err());
        assert!(submissions
            .submit(
                &mut store,
                draft(Side::Short, Level::Tp2),
                Some(token),
                quote,
                1000
            )
            .is_err());
        for expected in [1, 0] {
            assert_eq!(
                submissions
                    .submit(&mut store, input.clone(), Some(token), quote, 1000)
                    .unwrap()
                    .1
                    .len(),
                expected
            );
        }
    }
}
