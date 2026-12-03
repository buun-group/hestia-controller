//! Work a resource is doing now, such as a CI job on a runner. The client gathers every resource with a job into one
//! Active jobs page, whatever adapter it came from.

use serde::{Deserialize, Serialize};

/// Milliseconds in a second, a minute's seconds, an hour's minutes, a day's hours.
const MS: i64 = 1000;
const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
/// Days from 0000-03-01 to 1970-01-01, for the civil-date sum below.
const EPOCH_DAYS: i64 = 719_468;
/// Days in a 400-year era.
const ERA_DAYS: i64 = 146_097;

/// What kind of work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    /// A CI job: a GitHub Actions runner at work, as a runner, a pod or a container.
    Ci,
    /// A batch job, such as a Kubernetes Job's pod.
    Batch,
}

/// The work a resource is doing now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    /// What kind of work.
    pub kind: JobKind,
    /// When it started, in milliseconds since 1970, when the adapter knows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_ms: Option<i64>,
    /// The machine it runs on, such as a node or host name, when that is not its parent in the tree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
}

/// An RFC 3339 time in UTC (`2026-12-03T10:00:00Z`, fractions and offsets allowed) as milliseconds since 1970; none
/// when it is not one.
#[must_use]
pub fn rfc3339_ms(text: &str) -> Option<i64> {
    let text = text.trim();
    let number = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    if text.get(4..5)? != "-" || !matches!(text.get(10..11)?, "T" | "t" | " ") || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let rest = text.get(19..)?;
    let zone_at = rest.find(['Z', 'z', '+', '-']).unwrap_or(rest.len());
    let fraction = rest.get(..zone_at)?.strip_prefix('.').map_or(Some(0), |digits| {
        let millis: String = digits.chars().chain(std::iter::repeat('0')).take(3).collect();
        millis.parse::<i64>().ok()
    })?;
    let zone = rest.get(zone_at..)?;
    let offset = match zone.chars().next() {
        None | Some('Z' | 'z') => 0,
        Some(sign) => {
            let hours = zone.get(1..3)?.parse::<i64>().ok()?;
            let minutes = zone.get(4..6)?.parse::<i64>().ok()?;
            let total = hours * HOUR + minutes * MINUTE;
            if sign == '-' { -total } else { total }
        }
    };
    // Days since 1970 from a civil date (Howard Hinnant's algorithm).
    let shifted = if month <= 2 { year - 1 } else { year };
    let era = shifted.div_euclid(400);
    let year_of_era = shifted - era * 400;
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * ERA_DAYS + day_of_era - EPOCH_DAYS;
    Some((days * DAY + hour * HOUR + minute * MINUTE + second - offset) * MS + fraction)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_in_every_spelling() {
        assert_eq!(rfc3339_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(rfc3339_ms("2026-12-03T10:00:00Z"), Some(1_796_292_000_000));
        assert_eq!(rfc3339_ms("2026-12-03T10:00:00.25Z"), Some(1_796_292_000_250));
        assert_eq!(rfc3339_ms("2026-12-03T20:00:00+10:00"), Some(1_796_292_000_000));
        assert_eq!(rfc3339_ms("2026-12-03T10:00:00.123456789Z"), Some(1_796_292_000_123));
        assert_eq!(rfc3339_ms("yesterday"), None);
    }
}
