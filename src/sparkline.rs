//! Unicode block sparklines.
//!
//! Eight levels map to `▁▂▃▄▅▆▇█`. Scaling is linear; when no fixed maximum is
//! given the largest value in the series is used.

/// The eight block glyphs from lowest to highest.
pub const BLOCKS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

#[inline]
fn sanitize(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

/// Renders one block character per value, auto-scaled to the largest value.
///
/// Non-finite and negative values render as `▁`. An empty slice renders as an
/// empty string. An all-zero series renders as all `▁`.
pub fn sparkline(values: &[f64]) -> String {
    sparkline_scaled(values, None)
}

/// Renders one block character per value.
///
/// * `fixed_max = Some(max)` scales against `max`, clamping larger values to `█`.
///   A non-positive or non-finite `max` falls back to auto-scaling.
/// * `fixed_max = None` auto-scales to the largest finite value in `values`.
pub fn sparkline_scaled(values: &[f64], fixed_max: Option<f64>) -> String {
    if values.is_empty() {
        return String::new();
    }

    let max = match fixed_max {
        Some(m) if m.is_finite() && m > 0.0 => m,
        _ => values.iter().map(|&v| sanitize(v)).fold(0.0_f64, f64::max),
    };

    values
        .iter()
        .map(|&raw| {
            let value = sanitize(raw);
            let index = if max <= 0.0 {
                0
            } else {
                let ratio = (value / max).clamp(0.0, 1.0);
                (ratio * 7.0).round() as usize
            };
            BLOCKS[index.min(BLOCKS.len() - 1)]
        })
        .collect()
}

/// Renders the last `width` values of `values` as a sparkline. A `width` of 0
/// returns an empty string.
pub fn sparkline_tail(values: &[f64], width: usize, fixed_max: Option<f64>) -> String {
    if width == 0 || values.is_empty() {
        return String::new();
    }
    let start = values.len().saturating_sub(width);
    sparkline_scaled(&values[start..], fixed_max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_series_is_empty_string() {
        assert_eq!(sparkline(&[]), "");
        assert_eq!(sparkline_scaled(&[], Some(100.0)), "");
    }

    #[test]
    fn all_zero_series_uses_lowest_block() {
        assert_eq!(sparkline(&[0.0, 0.0, 0.0]), "▁▁▁");
    }

    #[test]
    fn eight_levels_map_to_all_blocks() {
        let values: Vec<f64> = (0..=7).map(|v| v as f64).collect();
        assert_eq!(sparkline(&values), "▁▂▃▄▅▆▇█");
    }

    #[test]
    fn fixed_max_scales_and_clamps() {
        assert_eq!(sparkline_scaled(&[0.0, 50.0, 100.0], Some(100.0)), "▁▅█");
        assert_eq!(sparkline_scaled(&[150.0, 200.0], Some(100.0)), "██");
        assert_eq!(sparkline_scaled(&[25.0], Some(100.0)), "▃");
    }

    #[test]
    fn non_finite_negative_and_bad_max_are_safe() {
        assert_eq!(sparkline(&[f64::NAN, -3.0, f64::INFINITY, 5.0]), "▁▁▁█");
        assert_eq!(sparkline_scaled(&[10.0, 5.0], Some(0.0)), "█▅");
        assert_eq!(sparkline_scaled(&[10.0, 5.0], Some(f64::NAN)), "█▅");
    }

    #[test]
    fn constant_positive_series_fills_blocks() {
        assert_eq!(sparkline(&[5.0, 5.0, 5.0]), "███");
    }

    #[test]
    fn tail_keeps_last_values() {
        let values: Vec<f64> = (0..=7).map(|v| v as f64).collect();
        assert_eq!(sparkline_tail(&values, 4, Some(7.0)), "▅▆▇█");
        assert_eq!(sparkline_tail(&values, 100, Some(7.0)), "▁▂▃▄▅▆▇█");
        assert_eq!(sparkline_tail(&values, 0, Some(7.0)), "");
    }

    #[test]
    fn every_generated_char_is_a_block() {
        let values = [1.0, 9.2, 3.3, 0.0, 44.0, 7.5];
        let rendered = sparkline(&values);
        assert_eq!(rendered.chars().count(), values.len());
        assert!(rendered.chars().all(|c| BLOCKS.contains(&c)));
    }
}
