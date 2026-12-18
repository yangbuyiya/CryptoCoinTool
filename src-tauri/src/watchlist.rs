use crate::store::{Config, Exchange, Pair, RuleStatus};
use serde::Deserialize;

pub fn demo_catalog() -> Vec<Pair> {
    demo_catalog_for(Exchange::Binance)
}

pub fn demo_catalog_for(exchange: Exchange) -> Vec<Pair> {
    ["BTC", "ETH", "SOL", "DOGE", "SHIB"]
        .iter()
        .map(|base| Pair {
            exchange,
            symbol: match exchange {
                Exchange::Binance => format!("{base}USDT"),
                Exchange::Okx => format!("{base}-USDT"),
            },
            base: (*base).into(),
            quote: "USDT".into(),
        })
        .collect()
}

pub fn search(catalog: &[Pair], query: &str) -> Vec<Pair> {
    let query: String = query
        .chars()
        .filter(|c| !matches!(c, '/' | '-' | ' '))
        .flat_map(char::to_uppercase)
        .collect();
    if query.is_empty() {
        return Vec::new();
    }
    let mut matches: Vec<_> = catalog
        .iter()
        .filter_map(|pair| {
            let symbol = pair.symbol.replace('-', "");
            symbol.find(&query).map(|position| (position != 0, pair))
        })
        .collect();
    matches.sort_by_key(|&(partial, pair)| (partial, &pair.symbol));
    matches
        .into_iter()
        .take(12)
        .map(|(_, pair)| pair.clone())
        .collect()
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum WatchlistEdit {
    Add { symbol: String },
    Move { symbol: String, up: bool },
    Remove { symbol: String },
    Reorder { symbols: Vec<String> },
}

pub fn apply(config: &mut Config, catalog: &[Pair], edit: WatchlistEdit) -> Result<(), String> {
    match edit {
        WatchlistEdit::Add { symbol } => {
            let pair = catalog
                .iter()
                .find(|pair| pair.symbol == symbol)
                .ok_or("当前行情源没有该交易对")?;
            if !config
                .watchlist
                .iter()
                .any(|current| current.symbol == symbol)
            {
                config.watchlist.push(pair.clone());
            }
        }
        WatchlistEdit::Move { symbol, up } => {
            let index = position(config, &symbol)?;
            let other = if up {
                index.checked_sub(1)
            } else {
                Some(index + 1)
            };
            if let Some(other) = other.filter(|other| *other < config.watchlist.len()) {
                config.watchlist.swap(index, other);
            }
        }
        WatchlistEdit::Reorder { symbols } => {
            let mut expected: Vec<_> = config.watchlist.iter().map(|p| p.symbol.as_str()).collect();
            let mut requested: Vec<_> = symbols.iter().map(String::as_str).collect();
            expected.sort_unstable();
            requested.sort_unstable();
            if expected != requested {
                return Err("自选列表已变化，请重新排序".into());
            }
            let mut pairs: std::collections::HashMap<_, _> = config
                .watchlist
                .drain(..)
                .map(|p| (p.symbol.clone(), p))
                .collect();
            config.watchlist = symbols
                .iter()
                .map(|symbol| pairs.remove(symbol).unwrap())
                .collect();
        }
        WatchlistEdit::Remove { symbol } => {
            let index = position(config, &symbol)?;
            let pair = config.watchlist.remove(index);
            config.indicator_owners.remove(&pair.symbol);
            for rule in config.rules.iter_mut().filter(|rule| rule.pair == pair) {
                rule.status = RuleStatus::Paused;
            }
        }
    }
    Ok(())
}

fn position(config: &Config, symbol: &str) -> Result<usize, String> {
    config
        .watchlist
        .iter()
        .position(|pair| pair.symbol == symbol)
        .ok_or_else(|| "自选中没有该交易对".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    #[test]
    fn same_base_on_two_exchanges_keeps_separate_rules_after_restart() {
        use crate::{alerts, market::Quote, store::RuleKind};
        let binance = demo_catalog();
        let okx = demo_catalog_for(Exchange::Okx);
        for query in ["btc", "BTC-USDT", "btc / usdt", "btcusdt"] {
            assert_eq!(search(&okx, query)[0].symbol, "BTC-USDT");
            assert_eq!(search(&binance, query)[0].symbol, "BTCUSDT");
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let mut store = Store::open(path.clone()).unwrap();
        store
            .edit(|config| {
                for catalog in [&binance, &okx] {
                    let symbol = catalog[0].symbol.clone();
                    apply(
                        config,
                        catalog,
                        WatchlistEdit::Add {
                            symbol: symbol.clone(),
                        },
                    )?;
                    alerts::apply(
                        config,
                        alerts::Edit::Add {
                            symbol,
                            kind: RuleKind::Buy,
                            comparison: None,
                            source: None,
                            side: None,
                            origin: None,
                            target: "100".into(),
                        },
                    )?;
                }
                config.market_source = Exchange::Okx;
                apply(
                    config,
                    &[],
                    WatchlistEdit::Reorder {
                        symbols: vec!["BTC-USDT".into(), "BTCUSDT".into()],
                    },
                )
            })
            .unwrap();
        let mut restored = Store::open(path).unwrap();
        assert_eq!(restored.config().market_source, Exchange::Okx);
        assert_eq!(
            restored.config().watchlist,
            [okx[0].clone(), binance[0].clone()]
        );
        restored
            .edit(|config| {
                let quote = Quote {
                    symbol: "BTC-USDT".into(),
                    price: 99.into(),
                    change: None,
                    time_ms: 1000,
                };
                let triggered = alerts::record_matches(config, &quote, 1000, false, None);
                assert_eq!(triggered.len(), 1);
                assert_eq!(triggered[0].pair.exchange, Exchange::Okx);
                apply(
                    config,
                    &[],
                    WatchlistEdit::Remove {
                        symbol: "BTC-USDT".into(),
                    },
                )
            })
            .unwrap();
        assert_eq!(restored.config().rules[0].status, RuleStatus::Enabled);
        assert_eq!(restored.config().rules[1].status, RuleStatus::Paused);
        assert_eq!(restored.config().watchlist, [binance[0].clone()]);
    }

    #[test]
    fn saves_deduplicated_order_and_removal() {
        let catalog = demo_catalog();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let mut store = Store::open(path.clone()).unwrap();
        assert_eq!(search(&catalog, "btc/usdt")[0].symbol, "BTCUSDT");
        for symbol in ["BTCUSDT", "BTCUSDT", "ETHUSDT"] {
            store
                .edit(|config| {
                    apply(
                        config,
                        &catalog,
                        WatchlistEdit::Add {
                            symbol: symbol.into(),
                        },
                    )
                })
                .unwrap();
        }
        store
            .edit(|config| {
                apply(
                    config,
                    &catalog,
                    WatchlistEdit::Move {
                        symbol: "ETHUSDT".into(),
                        up: true,
                    },
                )
            })
            .unwrap();
        let mut restored = Store::open(path).unwrap();
        assert_eq!(
            restored.config().watchlist,
            [catalog[1].clone(), catalog[0].clone()]
        );
        restored
            .edit(|config| {
                apply(
                    config,
                    &catalog,
                    WatchlistEdit::Remove {
                        symbol: "ETHUSDT".into(),
                    },
                )
            })
            .unwrap();
        assert_eq!(restored.config().watchlist, [catalog[0].clone()]);
    }

    #[test]
    fn removal_atomically_pauses_rules_and_readding_does_not_enable_them() {
        use crate::{alerts, market::Quote, store::RuleKind};
        use rust_decimal::Decimal;

        let catalog = demo_catalog();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let mut store = Store::open(file.clone()).unwrap();
        let add = |config: &mut Config| {
            apply(
                config,
                &catalog,
                WatchlistEdit::Add {
                    symbol: "BTCUSDT".into(),
                },
            )
        };
        let remove = |config: &mut Config| {
            apply(
                config,
                &catalog,
                WatchlistEdit::Remove {
                    symbol: "BTCUSDT".into(),
                },
            )
        };
        store.edit(add).unwrap();
        store
            .edit(|config| {
                alerts::apply(
                    config,
                    alerts::Edit::Add {
                        symbol: "BTCUSDT".into(),
                        kind: RuleKind::Buy,
                        comparison: None,
                        source: None,
                        side: None,
                        origin: None,
                        target: "65000".into(),
                    },
                )
            })
            .unwrap();
        let backup = dir.path().join("backup.json");
        std::fs::rename(&file, &backup).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert!(store.edit(remove).is_err());
        assert_eq!(store.config().watchlist.len(), 1);
        assert_eq!(store.config().rules[0].status, RuleStatus::Enabled);
        std::fs::remove_dir(&file).unwrap();
        std::fs::rename(&backup, &file).unwrap();
        store.edit(remove).unwrap();
        let quote = Quote {
            symbol: "BTCUSDT".into(),
            price: Decimal::new(64900, 0),
            change: None,
            time_ms: 1000,
        };
        assert!(store
            .edit(|c| Ok(alerts::record_matches(c, &quote, 1000, false, None)))
            .unwrap()
            .is_empty());
        let mut reopened = Store::open(file).unwrap();
        reopened.edit(add).unwrap();
        assert_eq!(reopened.config().rules[0].status, RuleStatus::Paused);
        assert!(reopened
            .edit(|c| Ok(alerts::record_matches(c, &quote, 1000, false, None)))
            .unwrap()
            .is_empty());
        reopened
            .edit(|c| {
                alerts::apply(
                    c,
                    alerts::Edit::SetEnabled {
                        id: 1,
                        enabled: true,
                    },
                )
            })
            .unwrap();
        assert_eq!(
            reopened
                .edit(|c| Ok(alerts::record_matches(c, &quote, 1000, false, None)))
                .unwrap()
                .len(),
            1
        );
    }
}
