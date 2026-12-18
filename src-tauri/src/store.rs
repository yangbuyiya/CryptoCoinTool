use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

const SCHEMA_VERSION: u32 = 3;
// Older builds ignore extra fields on a rule and would monitor spot prices.
// Only require the new format once a perpetual alert is actually saved.
const PERPETUAL_VERSION: u32 = 4;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Exchange {
    #[default]
    Binance,
    Okx,
}

impl Exchange {
    // 自选、提醒和图表均以原生现货代码为键。币安 BTCUSDT 与 OKX BTC-USDT
    // 可以共存；只有搜索时才忽略分隔符。
    pub fn for_symbol(symbol: &str) -> Self {
        if symbol.ends_with("-USDT") {
            Self::Okx
        } else {
            Self::Binance
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Binance => "Binance",
            Self::Okx => "OKX",
        }
    }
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

impl Side {
    pub fn comparison(self, kind: RuleKind) -> Comparison {
        match (self, kind) {
            (Self::Long, RuleKind::TakeProfit) | (Self::Short, RuleKind::StopLoss) => {
                Comparison::AtOrAbove
            }
            _ => Comparison::AtOrBelow,
        }
    }
}

/// The watchlist pair owns the rule. The alert may track a different instrument.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AlertSource {
    #[default]
    Spot,
    OkxMark,
    OkxLast,
}

impl AlertSource {
    pub fn is_spot(&self) -> bool {
        *self == Self::Spot
    }

    pub fn key(self, pair: &Pair) -> String {
        match self {
            Self::Spot => pair.symbol.clone(),
            Self::OkxMark => format!("okx:mark:{}-USDT-SWAP", pair.base),
            Self::OkxLast => format!("okx:last:{}-USDT-SWAP", pair.base),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    Stop,
    Tp1,
    Tp2,
}

pub use crate::interval::Interval;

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
    #[serde(default, skip_serializing_if = "AlertSource::is_spot")]
    pub source: AlertSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<Side>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
    pub target: Decimal,
    pub status: RuleStatus,
}

impl Rule {
    pub fn quote_key(&self) -> String {
        self.source.key(&self.pair)
    }

    pub fn watches(&self, symbol: &str) -> bool {
        if self.source.is_spot() {
            self.pair.symbol == symbol
        } else {
            symbol.starts_with("okx:") && self.quote_key() == symbol
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trigger {
    pub rule_id: u64,
    pub pair: Pair,
    pub kind: RuleKind,
    pub comparison: Comparison,
    #[serde(default, skip_serializing_if = "AlertSource::is_spot")]
    pub source: AlertSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<Side>,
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

/// 行情主面板的展示模式：默认（现有看板）、低调、隐身条、痕迹。
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Presentation {
    #[default]
    Default,
    Subtle,
    Strip,
    Trace,
}

impl Presentation {
    /// 隐身条与痕迹属于「隐身」模式：不发系统通知、任务栏中性化。
    pub fn is_stealth(self) -> bool {
        matches!(self, Self::Strip | Self::Trace)
    }

    /// 非默认模式的基准尺寸（宽、高），用于启动首帧与内容申报到达之前。
    pub fn baseline_size(self) -> Option<(u32, u32)> {
        match self {
            Self::Default => None,
            Self::Subtle => Some((164, 63)),
            // 隐身条与痕迹按三个币种的并排内容估算，申报尺寸会立刻接管。
            Self::Strip => Some((170, 18)),
            Self::Trace => Some((154, 13)),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WindowSettings {
    pub position: Option<[i32; 2]>,
    pub size: Option<[u32; 2]>,
    pub always_on_top: bool,
    pub opacity: u8,
    pub global_opacity: bool,
    pub free_resize: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boss_hotkey: Option<String>,
}

impl Default for WindowSettings {
    fn default() -> Self {
        Self {
            position: None,
            size: None,
            always_on_top: false,
            opacity: 100,
            global_opacity: false,
            free_resize: true,
            boss_hotkey: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ChartLayers {
    pub strokes: bool,
    pub segments: bool,
    pub centers: bool,
    pub plans: bool,
    pub volume: bool,
    pub macd: bool,
    pub signals: bool,
    pub alerts: bool,
}

impl Default for ChartLayers {
    fn default() -> Self {
        Self {
            strokes: true,
            segments: false,
            centers: true,
            plans: true,
            volume: true,
            macd: true,
            signals: false,
            alerts: true,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DisplayPrefs {
    pub show_change: bool,
    pub show_position_summary: bool,
    pub screenshot_protection: bool,
    pub presentation: Presentation,
}

impl Default for DisplayPrefs {
    fn default() -> Self {
        Self {
            show_change: true,
            show_position_summary: false,
            screenshot_protection: false,
            presentation: Presentation::Default,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub version: u32,
    #[serde(default)]
    pub market_source: Exchange,
    pub watchlist: Vec<Pair>,
    pub rules: Vec<Rule>,
    pub history: Vec<Trigger>,
    pub next_rule_id: u64,
    pub window: WindowSettings,
    #[serde(default)]
    pub chart_layers: ChartLayers,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub indicator_owners: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub display: DisplayPrefs,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: SCHEMA_VERSION,
            market_source: Exchange::default(),
            watchlist: Vec::new(),
            rules: Vec::new(),
            history: Vec::new(),
            next_rule_id: 1,
            window: WindowSettings::default(),
            chart_layers: ChartLayers::default(),
            indicator_owners: Default::default(),
            display: DisplayPrefs::default(),
        }
    }
}

pub struct Store {
    path: PathBuf,
    config: Config,
    legacy: Option<(u32, Vec<u8>)>,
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
                        Some((1, bytes))
                    }
                    Some(2) => {
                        json["version"] = SCHEMA_VERSION.into();
                        Some((2, bytes))
                    }
                    Some(3 | 4) => None,
                    _ => {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "不支持的配置版本",
                        ))
                    }
                };
                let config: Config = serde_json::from_value(json)?;
                for rule in &config.rules {
                    if !rule.source.is_spot() || rule.side.is_some() {
                        crate::alerts::validate_direction(
                            rule.kind,
                            Some(rule.comparison),
                            rule.origin,
                            rule.source,
                            rule.side,
                        )
                        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
                    }
                }
                (config, legacy)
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
            if pending.version == SCHEMA_VERSION
                && pending.rules.iter().any(|r| !r.source.is_spot())
            {
                pending.version = PERPETUAL_VERSION;
            }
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
        if let Some((version, bytes)) = &self.legacy {
            self.backup_legacy(parent, *version, bytes)?;
        } else if self.config.version == SCHEMA_VERSION
            && config.version == PERPETUAL_VERSION
            && self.path.try_exists()?
        {
            self.backup_legacy(parent, SCHEMA_VERSION, &fs::read(&self.path)?)?;
        }
        temp.persist(&self.path).map_err(|failure| failure.error)?;
        Ok(())
    }
    fn backup_legacy(&self, parent: &Path, version: u32, bytes: &[u8]) -> io::Result<()> {
        let mut copy = tempfile::NamedTempFile::new_in(parent)?;
        copy.write_all(bytes)?;
        copy.as_file().sync_all()?;
        for index in 0u64.. {
            let extension = if index == 0 {
                format!("v{version}.bak")
            } else {
                format!("v{version}.{index}.bak")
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
    use serde_json::json;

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
                    source: AlertSource::Spot,
                    side: None,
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
                    source: AlertSource::Spot,
                    side: None,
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

    #[test]
    fn presentation_defaults_to_default_mode() {
        assert_eq!(Presentation::default(), Presentation::Default);
        assert_eq!(DisplayPrefs::default().presentation, Presentation::Default);
        assert!(!Presentation::Default.is_stealth());
        assert!(!Presentation::Subtle.is_stealth());
        assert!(Presentation::Strip.is_stealth());
        assert!(Presentation::Trace.is_stealth());
        assert_eq!(Presentation::Default.baseline_size(), None);
        assert_eq!(Presentation::Subtle.baseline_size(), Some((164, 63)));
        assert_eq!(Presentation::Strip.baseline_size(), Some((170, 18)));
        assert_eq!(Presentation::Trace.baseline_size(), Some((154, 13)));
    }

    #[test]
    fn v3_config_without_presentation_field_keeps_default_mode() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("settings.json");
        let btc = json!({"exchange":"binance","symbol":"BTCUSDT","base":"BTC","quote":"USDT"});
        // v3 旧配置：display 里没有 presentation 字段
        fs::write(
            &file,
            serde_json::to_vec(&json!({
                "version":3,"watchlist":[btc],"rules":[],"history":[],
                "nextRuleId":1,
                "window":{"position":[120,80],"size":[312,180],"opacity":88,
                    "globalOpacity":false,"freeResize":true},
                "display":{"showChange":true}
            }))
            .unwrap(),
        )
        .unwrap();
        let config = Store::open(file.clone()).unwrap().config().clone();
        assert_eq!(config.market_source, Exchange::Binance);
        assert_eq!(config.display.presentation, Presentation::Default);
        assert!(config.display.show_change);
        assert!(!config.display.show_position_summary);
        assert!(!config.display.screenshot_protection);
        assert_eq!(config.window.boss_hotkey, None);
        // 编辑一次后落盘并重开，字段保留
        let mut store = Store::open(file).unwrap();
        store
            .edit(|c| {
                c.display.presentation = Presentation::Strip;
                c.display.show_position_summary = true;
                c.display.screenshot_protection = true;
                c.window.boss_hotkey = Some("Ctrl+Alt+KeyG".into());
                Ok(())
            })
            .unwrap();
        let reopened = Store::open(folder.path().join("settings.json")).unwrap();
        assert_eq!(reopened.config().display.presentation, Presentation::Strip);
        assert!(reopened.config().display.show_position_summary);
        assert!(reopened.config().display.screenshot_protection);
        assert_eq!(
            reopened.config().window.boss_hotkey.as_deref(),
            Some("Ctrl+Alt+KeyG")
        );
    }
}

#[cfg(test)]
mod migration_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn upgrades_v2_without_losing_origins_or_overwriting_previous_backups() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let pair = json!({"base":"ETH","quote":"USDT","symbol":"ETHUSDT","exchange":"binance"});
        let origin = json!({"side":"short","interval":"1h","closedAtMs":3600000,"level":"stop"});
        let old = json!({"version":2,"watchlist":[pair],"nextRuleId":44,
            "rules":[{"id":42,"pair":pair,"kind":"stopLoss","comparison":"atOrAbove","target":"90.03",
                "status":"triggered","origin":origin}],
            "history":[{"ruleId":42,"pair":pair,"kind":"stopLoss","comparison":"atOrAbove","target":"90.03",
                "price":"91.29","timeMs":3900000,"origin":origin,"delivery":"sent","recovered":false}],
            "window":{"position":[200,100],"size":[280,140],"opacity":56,"alwaysOnTop":true}});
        let bytes = serde_json::to_vec_pretty(&old).unwrap();
        fs::write(&path, &bytes).unwrap();
        let mut store = Store::open(path.clone()).unwrap();
        let before = store.config().clone();
        assert_eq!(before.version, 3);
        assert_eq!(before.rules[0].origin.unwrap().interval, Interval::Hour);
        assert_eq!(before.rules[0].origin, before.history[0].origin);
        assert_eq!(before.chart_layers, ChartLayers::default());
        let backup = path.with_extension("v2.bak");
        assert!(!backup.exists());
        fs::create_dir(&backup).unwrap();
        let change = |c: &mut Config| {
            c.chart_layers.volume = false;
            Ok(())
        };
        assert!(store.edit(change).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        fs::remove_dir(&backup).unwrap();
        fs::write(&backup, b"previous backup").unwrap();
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // Deny delete sharing to force the atomic replacement to fail.
            let lock = fs::OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(&path)
                .unwrap();
            assert!(store.edit(change).is_err());
            assert_eq!(store.config(), &before);
            assert_eq!(fs::read(&path).unwrap(), bytes);
            drop(lock);
        }
        store.edit(change).unwrap();
        let mut expected = before.clone();
        expected.chart_layers.volume = false;
        assert_eq!(Store::open(path.clone()).unwrap().config(), &expected);
        assert_eq!(fs::read(backup).unwrap(), b"previous backup");
        let copy = path.with_extension("v2.1.bak");
        assert_eq!(fs::read(&copy).unwrap(), bytes);
        fs::copy(copy, &path).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&fs::read(&path).unwrap()).unwrap(),
            old
        );
        assert_eq!(Store::open(path).unwrap().config(), &before);
    }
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
        assert_eq!(migrated.window.opacity, 72);
        assert!(!migrated.window.global_opacity);
        assert!(migrated.window.free_resize);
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
                c.window.global_opacity = true;
                c.window.free_resize = false;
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
