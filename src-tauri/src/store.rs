use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};

const SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Exchange {
    Binance,
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pair {
    pub exchange: Exchange,
    pub symbol: String,
    pub base: String,
    pub quote: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RuleKind {
    Buy,
    TakeProfit,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RuleStatus {
    Enabled,
    Paused,
    Triggered,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: u64,
    pub pair: Pair,
    pub kind: RuleKind,
    pub target: Decimal,
    pub status: RuleStatus,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trigger {
    pub rule_id: u64,
    pub pair: Pair,
    pub kind: RuleKind,
    pub target: Decimal,
    pub price: Decimal,
    pub time_ms: u64,
    pub recovered: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery: Option<Delivery>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Delivery {
    Pending,
    Sent,
    Failed,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WindowSettings {
    pub position: Option<[i32; 2]>,
    pub size: Option<[u32; 2]>,
    pub always_on_top: bool,
    pub opacity: u8,
}

impl Default for WindowSettings {
    fn default() -> Self {
        Self {
            position: None,
            size: None,
            always_on_top: false,
            opacity: 100,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub version: u32,
    pub watchlist: Vec<Pair>,
    pub rules: Vec<Rule>,
    pub history: Vec<Trigger>,
    pub next_rule_id: u64,
    pub window: WindowSettings,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: SCHEMA_VERSION,
            watchlist: Vec::new(),
            rules: Vec::new(),
            history: Vec::new(),
            next_rule_id: 1,
            window: WindowSettings::default(),
        }
    }
}

pub struct Store {
    path: PathBuf,
    config: Config,
}

impl Store {
    pub fn open(path: PathBuf) -> io::Result<Self> {
        let config = match fs::read(&path) {
            Ok(bytes) => {
                let config: Config = serde_json::from_slice(&bytes)?;
                if config.version != SCHEMA_VERSION {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "不支持的配置版本",
                    ));
                }
                config
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Config::default(),
            Err(error) => return Err(error),
        };
        Ok(Self { path, config })
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn edit<T>(
        &mut self,
        edit: impl FnOnce(&mut Config) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut pending = self.config.clone();
        let result = edit(&mut pending)?;
        if pending != self.config {
            self.save(&pending)
                .map_err(|error| format!("无法保存本地配置：{error}"))?;
            self.config = pending;
        }
        Ok(result)
    }

    fn save(&self, config: &Config) -> io::Result<()> {
        let parent = self
            .path
            .parent()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "配置缺少父目录"))?;
        fs::create_dir_all(parent)?;
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer(temp.as_file_mut(), config)?;
        temp.as_file().sync_all()?;
        temp.persist(&self.path).map_err(|failure| failure.error)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(base: &str) -> Pair {
        Pair {
            exchange: Exchange::Binance,
            symbol: format!("{base}USDT"),
            base: base.into(),
            quote: "USDT".into(),
        }
    }

    #[test]
    fn reopens_order_rules_and_history() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("settings.json");
        let mut store = Store::open(file.clone()).unwrap();
        store
            .edit(|config| {
                config.watchlist = vec![pair("ETH"), pair("BTC")];
                config.rules.push(Rule {
                    id: 1,
                    pair: pair("BTC"),
                    kind: RuleKind::Buy,
                    target: Decimal::new(65_000, 0),
                    status: RuleStatus::Triggered,
                });
                config.next_rule_id = 2;
                config.history.push(Trigger {
                    rule_id: 1,
                    pair: pair("BTC"),
                    kind: RuleKind::Buy,
                    target: Decimal::new(65_000, 0),
                    price: Decimal::new(64_900, 0),
                    time_ms: 100,
                    recovered: false,
                    delivery: None,
                });
                Ok(())
            })
            .unwrap();
        assert_eq!(Store::open(file).unwrap().config(), store.config());
    }

    #[test]
    fn keeps_committed_state_on_save_failure() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("settings.json");
        let mut store = Store::open(file.clone()).unwrap();
        store
            .edit(|config| {
                config.watchlist.push(pair("BTC"));
                Ok(())
            })
            .unwrap();
        let committed = fs::read(&file).unwrap();
        store.path = folder.path().to_owned();
        assert!(store
            .edit(|config| {
                config.watchlist.clear();
                Ok(())
            })
            .is_err());
        assert_eq!(store.config().watchlist, [pair("BTC")]);
        assert_eq!(fs::read(file).unwrap(), committed);
    }

    #[test]
    fn rejects_bad_config_without_overwriting_it() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("settings.json");
        fs::write(&file, "{invalid").unwrap();
        assert!(Store::open(file.clone()).is_err());
        assert_eq!(fs::read_to_string(file).unwrap(), "{invalid");
    }
}
