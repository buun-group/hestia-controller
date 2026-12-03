//! Numbers as people read them. Adapters send raw values with a unit; only this module turns them into text.

use hestia_core::Unit;

const KIB: f64 = 1024.0;
/// Binary size steps.
const SIZE_UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
/// Network rates in bits a second, decimal steps.
const RATE_UNITS: [&str; 4] = ["b/s", "Kb/s", "Mb/s", "Gb/s"];
const SECONDS_PER_MINUTE: f64 = 60.0;
const SECONDS_PER_HOUR: f64 = 3600.0;
const SECONDS_PER_DAY: f64 = 86_400.0;

/// One reading, with its unit.
#[must_use]
pub fn metric(value: f64, unit: Unit) -> String {
    match unit {
        Unit::Percent => format!("{value:.0}%"),
        Unit::Bytes => size(value),
        Unit::BytesPerSecond => rate(value),
        Unit::Celsius => format!("{value:.0} °C"),
        Unit::Count => format!("{value:.0}"),
        Unit::Seconds => duration(value),
    }
}

/// A reading against its most, such as `14.2 TB of 21.8 TB`.
#[must_use]
pub fn of(value: f64, max: f64, unit: Unit) -> String {
    if unit == Unit::Percent {
        return metric(value, unit);
    }
    format!("{} of {}", metric(value, unit), metric(max, unit))
}

/// How full a gauge is, from 0 to 1.
#[must_use]
pub fn fraction(value: f64, max: f64) -> f32 {
    if max <= 0.0 {
        return 0.0;
    }
    #[expect(clippy::cast_possible_truncation, reason = "a gauge fraction needs no more than f32 precision")]
    let fraction = (value / max).clamp(0.0, 1.0) as f32;
    fraction
}

fn size(bytes: f64) -> String {
    scaled(bytes, KIB, &SIZE_UNITS)
}

fn rate(bytes_per_second: f64) -> String {
    scaled(bytes_per_second * 8.0, 1000.0, &RATE_UNITS)
}

/// Divides by `step` until the value fits, then writes it with one decimal under 10 and none above.
fn scaled(mut value: f64, step: f64, units: &[&str]) -> String {
    let mut index = 0;
    while value >= step && index + 1 < units.len() {
        value /= step;
        index += 1;
    }
    let unit = units.get(index).copied().unwrap_or_default();
    if index == 0 || value >= 10.0 { format!("{value:.0} {unit}") } else { format!("{value:.1} {unit}") }
}

fn duration(seconds: f64) -> String {
    if seconds >= SECONDS_PER_DAY {
        format!("{:.0}d {:.0}h", (seconds / SECONDS_PER_DAY).floor(), (seconds % SECONDS_PER_DAY / SECONDS_PER_HOUR).floor())
    } else if seconds >= SECONDS_PER_HOUR {
        format!("{:.0}h {:.0}m", (seconds / SECONDS_PER_HOUR).floor(), (seconds % SECONDS_PER_HOUR / SECONDS_PER_MINUTE).floor())
    } else if seconds >= SECONDS_PER_MINUTE {
        format!("{:.0}m", (seconds / SECONDS_PER_MINUTE).floor())
    } else {
        format!("{seconds:.0}s")
    }
}

/// How long since a Unix-millisecond start, from `now_ms`, such as `12m` or `1h 4m`.
#[must_use]
pub fn running_for(start_ms: i64, now_ms: u64) -> String {
    let start = u64::try_from(start_ms).unwrap_or(0);
    #[expect(clippy::cast_precision_loss, reason = "a span in seconds needs no more precision")]
    let seconds = now_ms.saturating_sub(start) as f64 / 1000.0;
    duration(seconds)
}

/// How long ago a Unix-millisecond time was, from `now_ms`, such as `3s ago`.
#[must_use]
pub fn ago(then_ms: u64, now_ms: u64) -> String {
    #[expect(clippy::cast_precision_loss, reason = "an age in seconds needs no more precision")]
    let seconds = now_ms.saturating_sub(then_ms) as f64 / 1000.0;
    if seconds < 1.0 { "just now".to_owned() } else { format!("{} ago", duration(seconds)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_use_binary_steps() {
        assert_eq!(metric(512.0, Unit::Bytes), "512 B");
        assert_eq!(metric(2.5 * KIB * KIB * KIB, Unit::Bytes), "2.5 GB");
        assert_eq!(metric(21.8 * KIB.powi(4), Unit::Bytes), "22 TB");
    }

    #[test]
    fn rates_are_shown_in_bits() {
        assert_eq!(metric(125_000.0, Unit::BytesPerSecond), "1.0 Mb/s");
        assert_eq!(metric(12_500_000.0, Unit::BytesPerSecond), "100 Mb/s");
    }

    #[test]
    fn gauges_stay_between_empty_and_full() {
        assert!((fraction(5.0, 10.0) - 0.5).abs() < f32::EPSILON);
        assert!((fraction(12.0, 10.0) - 1.0).abs() < f32::EPSILON);
        assert!(fraction(1.0, 0.0).abs() < f32::EPSILON);
    }

    #[test]
    fn ages_read_naturally() {
        assert_eq!(ago(1_000, 1_500), "just now");
        assert_eq!(ago(0, 65_000), "1m ago");
        assert_eq!(metric(90_061.0, Unit::Seconds), "1d 1h");
    }
}
