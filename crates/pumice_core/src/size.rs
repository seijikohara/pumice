//! Sizes as text.

/// The factor between two units. The Finder also counts in thousands.
const STEP: f64 = 1000.0;
const UNITS: [&str; 5] = ["KB", "MB", "GB", "TB", "PB"];

/// Returns a size as the Finder shows it, such as "1.5 GB".
pub fn format_size(bytes: u64) -> String {
    if bytes < STEP as u64 {
        return format!("{bytes} bytes");
    }
    let mut size = bytes as f64 / STEP;
    let mut unit = 0;
    // A size that rounds up to 1000 belongs to the next unit.
    while size >= STEP - 0.5 && unit + 1 < UNITS.len() {
        size /= STEP;
        unit += 1;
    }
    let decimals = usize::from(size < 99.95 && unit > 0);
    format!("{size:.decimals$} {}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unit_follows_the_size() {
        assert_eq!(format_size(0), "0 bytes");
        assert_eq!(format_size(999), "999 bytes");
        assert_eq!(format_size(1000), "1 KB");
        assert_eq!(format_size(999_600), "1.0 MB");
        assert_eq!(format_size(1_540_000_000), "1.5 GB");
        assert_eq!(format_size(494_384_795_648), "494 GB");
        assert_eq!(format_size(2_000_000_000_000), "2.0 TB");
    }
}
