//! Kubernetes quantities, such as `250m` cores or `16Gi` of memory, read as plain numbers.

/// A CPU quantity in cores: `2`, `250m`, `123456789n`.
#[must_use]
pub fn cores(text: &str) -> Option<f64> {
    let (number, scale) = match text.char_indices().last()? {
        (index, 'n') => (&text[..index], 1e-9),
        (index, 'u') => (&text[..index], 1e-6),
        (index, 'm') => (&text[..index], 1e-3),
        _ => (text, 1.0),
    };
    number.parse::<f64>().ok().map(|value| value * scale)
}

/// A memory quantity in bytes: `16Gi`, `2048Ki`, `1G`, `512`.
#[must_use]
pub fn bytes(text: &str) -> Option<f64> {
    const UNITS: [(&str, f64); 8] =
        [("Ki", 1024.0), ("Mi", 1_048_576.0), ("Gi", 1_073_741_824.0), ("Ti", 1_099_511_627_776.0), ("k", 1e3), ("M", 1e6), ("G", 1e9), ("T", 1e12)];
    let (number, scale) = UNITS.iter().find_map(|(suffix, scale)| text.strip_suffix(suffix).map(|number| (number, *scale))).unwrap_or((text, 1.0));
    number.parse::<f64>().ok().map(|value| value * scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantities_read_in_cores_and_bytes() {
        assert_eq!(cores("250m"), Some(0.25));
        assert_eq!(cores("2"), Some(2.0));
        assert!(cores("1500000000n").is_some_and(|value| (value - 1.5).abs() < 1e-9));
        assert_eq!(bytes("2Ki"), Some(2048.0));
        assert_eq!(bytes("1G"), Some(1e9));
    }
}
