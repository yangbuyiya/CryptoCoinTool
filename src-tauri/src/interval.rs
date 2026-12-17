use chrono::{DateTime, Datelike, Months, Utc};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Interval {
    #[serde(rename = "1m")]
    Minute,
    #[serde(rename = "5m")]
    Five,
    #[serde(rename = "15m")]
    Quarter,
    #[serde(rename = "30m")]
    Half,
    #[serde(rename = "1h")]
    Hour,
    #[serde(rename = "4h")]
    Four,
    #[serde(rename = "1d")]
    Day,
    #[serde(rename = "1w")]
    Week,
    #[serde(rename = "1M")]
    Month,
}

impl Interval {
    pub fn name(self) -> &'static str {
        match self {
            Self::Minute => "1m",
            Self::Five => "5m",
            Self::Quarter => "15m",
            Self::Half => "30m",
            Self::Hour => "1h",
            Self::Four => "4h",
            Self::Day => "1d",
            Self::Week => "1w",
            Self::Month => "1M",
        }
    }
    /// OKX defaults to UTC+8 for daily and longer candles. Use the UTC series
    /// for both REST and WebSocket so every series matches the chart boundaries.
    pub fn okx_bar(self) -> &'static str {
        match self {
            Self::Minute | Self::Five | Self::Quarter | Self::Half => self.name(),
            Self::Hour => "1H",
            Self::Four => "4H",
            Self::Day => "1Dutc",
            Self::Week => "1Wutc",
            Self::Month => "1Mutc",
        }
    }
    fn duration(self) -> u64 {
        (match self {
            Self::Minute => 1,
            Self::Five => 5,
            Self::Quarter => 15,
            Self::Half => 30,
            Self::Hour => 60,
            Self::Four => 240,
            Self::Day => 1440,
            Self::Week => 10080,
            Self::Month => unreachable!(),
        }) * 60_000
    }
    pub fn floor(self, ms: u64) -> Option<u64> {
        match self {
            Self::Month => {
                let date =
                    DateTime::<Utc>::from_timestamp_millis(ms.try_into().ok()?)?.date_naive();
                Some(
                    date.with_day(1)?
                        .and_hms_opt(0, 0, 0)?
                        .and_utc()
                        .timestamp_millis() as u64,
                )
            }
            Self::Week => {
                let monday = 4 * 86_400_000;
                Some((ms.checked_sub(monday)? / self.duration()) * self.duration() + monday)
            }
            _ => Some(ms / self.duration() * self.duration()),
        }
    }
    pub fn shift(self, ms: u64, bars: i32) -> Option<u64> {
        if self == Self::Month {
            let at = DateTime::<Utc>::from_timestamp_millis(ms.try_into().ok()?)?;
            let n = Months::new(bars.unsigned_abs());
            let to = if bars < 0 {
                at.checked_sub_months(n)?
            } else {
                at.checked_add_months(n)?
            };
            to.timestamp_millis().try_into().ok()
        } else {
            ms.checked_add_signed(i64::from(bars) * self.duration() as i64)
        }
    }
    pub fn valid_close(self, ms: u64) -> bool {
        ms > 0 && ms <= 253_402_300_799_999 && self.floor(ms) == Some(ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn okx_bars_use_utc_for_calendar_intervals() {
        for (interval, bar) in [
            (Interval::Minute, "1m"),
            (Interval::Five, "5m"),
            (Interval::Quarter, "15m"),
            (Interval::Half, "30m"),
            (Interval::Hour, "1H"),
            (Interval::Four, "4H"),
            (Interval::Day, "1Dutc"),
            (Interval::Week, "1Wutc"),
            (Interval::Month, "1Mutc"),
        ] {
            assert_eq!(interval.okx_bar(), bar);
        }
    }
    #[test]
    fn same_utc_boundaries_as_webview() {
        let cases: Vec<(Interval, String, String, String)> =
            serde_json::from_str(include_str!("../../scripts/fixtures/chart-utc.json")).unwrap();
        let stamp = |s: &str| s.parse::<DateTime<Utc>>().unwrap().timestamp_millis() as u64;
        for (i, instant, begin, end) in cases {
            let ms = stamp(&begin);
            assert_eq!(i.floor(stamp(&instant)), Some(ms));
            assert_eq!(i.shift(ms, 1), Some(stamp(&end)));
            assert_eq!(i.shift(stamp(&end), -1), Some(ms));
            assert!(i.valid_close(ms));
            assert!(!i.valid_close(ms + 1));
            assert!(!i.valid_close(ms / 1000));
            assert_eq!(serde_json::to_value(i).unwrap(), i.name());
        }
        assert!(Interval::Quarter.valid_close(900_000));
        assert!(!Interval::Hour.valid_close(900_000));
        assert!(serde_json::from_str::<Interval>("\"2h\"").is_err());
    }
}
