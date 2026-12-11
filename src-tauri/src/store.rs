use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

const SCHEMA_VERSION: u32 = 2;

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
    StopLoss,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Comparison {
    AtOrBelow,
    AtOrAbove,
}

impl RuleKind {
    pub fn default_comparison(self) -> Comparison {
        match self {
            Self::Buy | Self::StopLoss => Comparison::AtOrBelow,
            Self::TakeProfit => Comparison::AtOrAbove,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    Long,
    Short,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    Stop,
    Tp1,
    Tp2,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Interval {
    #[serde(rename = "1h")]
    Hour,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Origin {
    pub side: Side,
    pub interval: Interval,
    pub closed_at_ms: u64,
    pub level: Level,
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
    pub comparison: Comparison,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
    pub target: Decimal,
    pub status: RuleStatus,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trigger {
    pub rule_id: u64,
    pub pair: Pair,
    pub kind: RuleKind,
    pub comparison: Comparison,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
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
#[serde(default, rename_all = "camelCase")]
pub struct DisplayPrefs {
    pub show_change: bool,
}

impl Default for DisplayPrefs {
    fn default() -> Self {
        Self { show_change: true }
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
    #[serde(default)]
    pub display: DisplayPrefs,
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
            display: DisplayPrefs::default(),
        }
    }
}

pub struct Store {
    path: PathBuf,
    config: Config,
    legacy: Option<Vec<u8>>,
}

impl Store {
    pub fn open(path: PathBuf) -> io::Result<Self> {
        let (config, legacy) = match fs::read(&path) {
            Ok(bytes) => {
                let mut json: serde_json::Value = serde_json::from_slice(&bytes)?;
                let legacy = match json.get("version").and_then(|v| v.as_u64()) {
                    Some(1) => {
                        for key in ["rules", "history"] {
                            let entries = json[key]
                                .as_array_mut()
                                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, key))?;
                            for entry in entries {
                                let comparison = match entry["kind"].as_str() {
                                    Some("buy") => Comparison::AtOrBelow,
                                    Some("takeProfit") => Comparison::AtOrAbove,
                                    _ => {
                                        return Err(io::Error::new(
                                            io::ErrorKind::InvalidData,
                                            "旧规则类型无效",
                                        ))
                                    }
                                };
                                entry["comparison"] = serde_json::to_value(comparison)?;
                            }
                        }
                        json["version"] = SCHEMA_VERSION.into();
                        Some(bytes)
                    }
                    Some(2) => None,
                    _ => {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "不支持的配置版本",
                        ))
                    }
                };
                (serde_json::from_value(json)?, legacy)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => (Config::default(), None),
            Err(error) => return Err(error),
        };
        Ok(Self {
            path,
            config,
            legacy,
        })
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
            self.legacy = None;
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
        if let Some(bytes) = &self.legacy {
            self.backup_legacy(parent, bytes)?;
        }
        temp.persist(&self.path).map_err(|failure| failure.error)?;
        Ok(())
    }
    fn backup_legacy(&self, parent: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut copy = tempfile::NamedTempFile::new_in(parent)?;
        copy.write_all(bytes)?;
        copy.as_file().sync_all()?;
        for index in 0u64.. {
            let extension = if index == 0 {
                "v1.bak".into()
            } else {
                format!("v1.{index}.bak")
            };
            let path = self.path.with_extension(extension);
            match copy.persist_noclobber(&path) {
                Ok(_) => return Ok(()),
                Err(err) if err.error.kind() == io::ErrorKind::AlreadyExists => {
                    if fs::read(path)? == bytes {
                        return Ok(());
                    }
                    copy = err.file;
                }
                Err(err) => return Err(err.error),
            }
        }
        unreachable!()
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
                    comparison: Comparison::AtOrBelow,
                    origin: None,
                    target: Decimal::new(65_000, 0),
                    status: RuleStatus::Triggered,
                });
                config.next_rule_id = 2;
                config.history.push(Trigger {
                    rule_id: 1,
                    pair: pair("BTC"),
                    kind: RuleKind::Buy,
                    comparison: Comparison::AtOrBelow,
                    origin: None,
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

#[cfg(test)]
mod migration_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn backs_up_exact_v1_only_on_successful_edit_and_preserves_ids_history_and_order() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let btc = json!({"exchange":"binance","symbol":"BTCUSDT","base":"BTC","quote":"USDT"});
        let eth = json!({"exchange":"binance","symbol":"ETHUSDT","base":"ETH","quote":"USDT"});
        let old = json!({"version":1,"watchlist":[eth,btc],"rules":[
            {"id":4,"pair":btc,"kind":"buy","target":"0.000000125","status":"paused"},
            {"id":7,"pair":eth,"kind":"takeProfit","target":"3140.50","status":"triggered"}],
            "history":[{"ruleId":7,"pair":eth,"kind":"takeProfit","target":"3140.50","price":"3141.12","timeMs":120,"recovered":true,"delivery":"sent"}],
            "nextRuleId":19,"window":{"opacity":72,"alwaysOnTop":true}});
        let original = serde_json::to_vec_pretty(&old).unwrap();
        fs::write(&path, &original).unwrap();
        let mut store = Store::open(path.clone()).unwrap();
        let migrated = store.config().clone();
        assert_eq!(migrated.rules[0].comparison, Comparison::AtOrBelow);
        assert_eq!(migrated.rules[1].comparison, Comparison::AtOrAbove);
        assert_eq!(migrated.history[0].comparison, Comparison::AtOrAbove);
        assert_eq!(migrated.history[0].delivery, Some(Delivery::Sent));
        assert_eq!(migrated.rules[0].target.to_string(), "0.000000125");
        assert_eq!(migrated.watchlist[0].base, "ETH");
        assert_eq!((migrated.rules[1].id, migrated.next_rule_id), (7, 19));
        assert_eq!(migrated.rules[1].status, RuleStatus::Triggered);
        let backup = path.with_extension("v1.bak");
        fs::create_dir(&backup).unwrap();
        assert!(store
            .edit(|c| {
                c.window.opacity = 80;
                Ok(())
            })
            .is_err());
        assert_eq!(store.config(), &migrated);
        assert_eq!(fs::read(&path).unwrap(), original);
        fs::remove_dir(&backup).unwrap();
        store
            .edit(|c| {
                c.window.opacity = 80;
                Ok(())
            })
            .unwrap();
        assert_eq!(fs::read(&backup).unwrap(), original);
        assert_eq!(Store::open(backup).unwrap().config(), &migrated);
        assert_eq!(Store::open(path).unwrap().config(), store.config());
    }

    #[test]
    fn config_without_display_field_defaults_to_showing_change() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let btc = json!({"exchange":"binance","symbol":"BTCUSDT","base":"BTC","quote":"USDT"});
        // v2 旧配置：没有 display 字段
        fs::write(
            &path,
            serde_json::to_vec(&json!({
                "version":2,"watchlist":[btc],"rules":[],"history":[],
                "nextRuleId":1,"window":{"opacity":72,"alwaysOnTop":true}
            }))
            .unwrap(),
        )
        .unwrap();
        let v2 = Store::open(path.clone()).unwrap().config().clone();
        assert!(v2.display.show_change);
        assert_eq!(v2.window.opacity, 72);
        assert_eq!(v2.watchlist[0].base, "BTC");
        assert_eq!(v2.rules.len(), 0);
        // v1 旧配置：迁移路径同样得到默认显示偏好
        fs::write(
            &path,
            serde_json::to_vec(&json!({
                "version":1,"watchlist":[btc],"rules":[],
                "history":[],"nextRuleId":1,"window":{"opacity":50,"alwaysOnTop":false}
            }))
            .unwrap(),
        )
        .unwrap();
        let mut store = Store::open(path.clone()).unwrap();
        assert!(store.config().display.show_change);
        assert_eq!(store.config().window.opacity, 50);
        // 编辑一次后落盘并重开，display 字段保留
        store.edit(|c| Ok(c.display.show_change = false)).unwrap();
        assert!(!Store::open(path).unwrap().config().display.show_change);
    }
}
