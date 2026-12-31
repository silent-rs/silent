use cron::Schedule;
use jiff::{Timestamp, ZonedDateTime, tz::TimeZone};
use serde::{Serialize, Serializer};
use std::str::FromStr;

#[derive(Debug, Clone)]
pub enum ProcessTime {
    /// 一次性任务按绝对时间执行，不受系统时区变化影响。
    Datetime(Timestamp),
    /// cron 表达式按系统本地时间匹配。
    Crontab(Box<Schedule>),
}

impl Serialize for ProcessTime {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            // 延续原来的本地时间 + 数字偏移格式，不附加 IANA 时区名。
            Self::Datetime(d) => serializer.collect_str(
                &d.to_zoned_datetime(TimeZone::system())
                    .strftime("%F %T%.f %:z"),
            ),
            Self::Crontab(s) => serializer.collect_str(s),
        }
    }
}

impl TryFrom<String> for ProcessTime {
    type Error = anyhow::Error;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl TryFrom<&str> for ProcessTime {
    type Error = anyhow::Error;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl FromStr for ProcessTime {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if let Ok(timestamp) = value
            .parse::<Timestamp>()
            .or_else(|_| Timestamp::strptime("%F %T%.f %:z", value))
        {
            return Ok(Self::Datetime(timestamp));
        }
        Ok(Self::Crontab(Box::new(value.parse()?)))
    }
}

impl From<Timestamp> for ProcessTime {
    fn from(value: Timestamp) -> Self {
        Self::Datetime(value)
    }
}

impl From<ZonedDateTime> for ProcessTime {
    fn from(value: ZonedDateTime) -> Self {
        Self::Datetime(value.timestamp())
    }
}

impl ProcessTime {
    pub(crate) fn is_active(&self) -> bool {
        match self {
            Self::Datetime(datetime) => {
                datetime.as_millisecond() <= Timestamp::now().as_millisecond()
            }
            Self::Crontab(crontab) => crontab.includes(&ZonedDateTime::now()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_process_time() {
        let now = Timestamp::now();
        assert!(!ProcessTime::from(now + std::time::Duration::from_secs(10)).is_active());
        assert!(ProcessTime::from(now).is_active());
        assert!(ProcessTime::try_from("* * * * * *").unwrap().is_active());
        assert!(
            !ProcessTime::try_from("0 0 0 1 1 ? 2015")
                .unwrap()
                .is_active()
        );
        assert!(ProcessTime::try_from("2023-01-01 00:00:00").is_err());
    }

    #[test]
    fn accepts_whole_seconds_and_rejects_invalid_cron() {
        let legacy: ProcessTime = "2026-01-01 08:00:00 +08:00".parse().unwrap();
        let expected: Timestamp = "2026-01-01T00:00:00Z".parse().unwrap();
        assert!(matches!(legacy, ProcessTime::Datetime(t) if t == expected));
        assert!("not a schedule".parse::<ProcessTime>().is_err());
        let cron = "0 30 8 * * * *".parse::<ProcessTime>().unwrap();
        assert_eq!(serde_json::to_value(cron).unwrap(), "0 30 8 * * * *");
    }

    #[test]
    fn datetime_preserves_instant_across_offsets_and_legacy_strings() {
        let expected: Timestamp = "2023-01-01T00:00:00.123Z".parse().unwrap();
        for input in [
            "2023-01-01T08:00:00.123+08:00",
            "2023-01-01 08:00:00.123 +08:00",
        ] {
            let time = ProcessTime::try_from(input.to_owned()).unwrap();
            let encoded = serde_json::to_value(time).unwrap();
            let parsed: ProcessTime = encoded.as_str().unwrap().parse().unwrap();
            assert!(matches!(parsed, ProcessTime::Datetime(t) if t == expected));
        }
    }
}
