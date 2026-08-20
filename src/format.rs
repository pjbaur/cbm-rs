/// Format a bandwidth the way cbm does: value scaled by 1000s into a
/// width-8 two-decimal field, SI prefix, and B/s or b/s unit.
#[allow(dead_code)]
pub fn format_bandwidth(bytes_per_second: f64, show_bits: bool) -> String {
    const PREFIXES: [&str; 9] = ["", "k", "M", "G", "T", "P", "E", "Z", "Y"];

    let (mut value, unit) = if show_bits {
        (bytes_per_second * 8.0, "b/s")
    } else {
        (bytes_per_second, "B/s")
    };

    let mut prefix = 0;
    while prefix + 1 < PREFIXES.len() && value > 1000.0 {
        value /= 1000.0;
        prefix += 1;
    }

    let prefix_str = PREFIXES[prefix];
    if prefix_str.is_empty() {
        format!("{value:>8.2}  {}", unit)
    } else {
        format!("{value:>8.2} {}{}", prefix_str, unit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_bytes() {
        assert_eq!(format_bandwidth(0.0, false), "    0.00  B/s");
    }

    #[test]
    fn kilo_boundary_uses_decimal_1000() {
        assert_eq!(format_bandwidth(1234.0, false), "    1.23 kB/s");
        assert_eq!(format_bandwidth(1234.0, true), "    9.87 kb/s");
    }

    #[test]
    fn exact_1000_stays_unprefixed() {
        assert_eq!(format_bandwidth(1000.0, false), " 1000.00  B/s");
    }

    #[test]
    fn width_is_value_only() {
        // value field is width 8; " 123.45" + " " + "" + "B/s"
        assert_eq!(format_bandwidth(123.45, false), "  123.45  B/s");
    }

    #[test]
    fn prefix_caps_at_yotta() {
        // 1e30 would divide past Y; the prefix array must cap at Y (C
        // reads out of bounds here — deliberate fix in the port).
        let s = format_bandwidth(1e30, false);
        assert!(s.ends_with("YB/s"));
    }
}
