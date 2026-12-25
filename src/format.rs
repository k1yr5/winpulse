//! Human-readable formatters and duration parsing. No external date/time crate.

const BYTE_UNITS: [&str; 7] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];

/// Formats a byte count using 1024-based units, e.g. `512 B`, `1.5 KiB`, `12.3 GiB`.
pub fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit < BYTE_UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    // Avoid printing "1024.0 KiB" for values that round up to the next unit.
    if unit < BYTE_UNITS.len() - 1 && (value * 10.0).round() / 10.0 >= 1024.0 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", BYTE_UNITS[unit])
}

/// Formats a percentage with one decimal place. Non-finite and negative values
/// become `0.0%`.
pub fn format_percent(value: f32) -> String {
    let clean = if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    };
    format!("{clean:.1}%")
}

/// Formats a non-negative duration compactly:
/// `42s`, `2m 05s`, `3h 07m`, `1d 04h`.
pub fn format_duration(total_seconds: u64) -> String {
    if total_seconds < 60 {
        return format!("{total_seconds}s");
    }
    if total_seconds < 3_600 {
        let minutes = total_seconds / 60;
        let seconds = total_seconds % 60;
        return format!("{minutes}m {seconds:02}s");
    }
    if total_seconds < 86_400 {
        let hours = total_seconds / 3_600;
        let minutes = (total_seconds % 3_600) / 60;
        return format!("{hours}h {minutes:02}m");
    }
    let days = total_seconds / 86_400;
    let hours = (total_seconds % 86_400) / 3_600;
    format!("{days}d {hours:02}h")
}

/// Converts Unix seconds to a UTC calendar date and time.
///
/// Uses Howard Hinnant's civil-from-days algorithm, so no date crate is needed.
fn utc_parts(unix_seconds: u64) -> (u64, u64, u64, u64, u64, u64) {
    let days = unix_seconds / 86_400;
    let secs_of_day = unix_seconds % 86_400;
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;

    let z = days as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };

    (year as u64, month, day, hour, minute, second)
}

/// `YYYY-MM-DD HH:MM:SS UTC`.
pub fn format_datetime_utc(unix_seconds: u64) -> String {
    let (year, month, day, hour, minute, second) = utc_parts(unix_seconds);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC")
}

/// `HH:MM:SS` in UTC.
pub fn format_clock_utc(unix_seconds: u64) -> String {
    let (_, _, _, hour, minute, second) = utc_parts(unix_seconds);
    format!("{hour:02}:{minute:02}:{second:02}")
}

/// Parses durations such as `60s`, `5m`, `2h`, `1d` or a bare number of seconds.
/// Zero-length and negative durations are rejected.
pub fn parse_duration(text: &str) -> Result<u64, String> {
    let text = text.trim().to_ascii_lowercase();
    if text.is_empty() {
        return Err("duration is empty (examples: 60s, 5m, 2h, 1d)".to_string());
    }
    let split = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    if number.is_empty() {
        return Err(format!(
            "invalid duration '{text}' (examples: 60s, 5m, 2h, 1d)"
        ));
    }
    let amount: u64 = number
        .parse()
        .map_err(|_| format!("invalid duration '{text}': number is too large"))?;
    let multiplier: u64 = match unit.trim() {
        "" | "s" | "sec" | "secs" | "second" | "seconds" => 1,
        "m" | "min" | "mins" | "minute" | "minutes" => 60,
        "h" | "hr" | "hrs" | "hour" | "hours" => 3_600,
        "d" | "day" | "days" => 86_400,
        other => {
            return Err(format!(
                "invalid duration unit '{other}' (use s, m, h, or d)"
            ))
        }
    };
    let total = amount
        .checked_mul(multiplier)
        .ok_or_else(|| format!("duration '{text}' is too large"))?;
    if total == 0 {
        return Err("duration must be greater than zero".to_string());
    }
    Ok(total)
}

/// Earliest plausible process start time: 2000-01-01 00:00:00 UTC. Some
/// protected Windows processes report bogus 1960s/1970s start times; winpulse
/// shows their age as `-` instead of "20812d".
pub const EARLIEST_PLAUSIBLE_START_TIME: u64 = 946_684_800;

/// Formats the age of a process started at `start_unix`, or `-` when the
/// start time is missing/implausible.
pub fn format_age(now_unix: u64, start_unix: u64) -> String {
    if start_unix < EARLIEST_PLAUSIBLE_START_TIME {
        "-".to_string()
    } else {
        format_duration(now_unix.saturating_sub(start_unix))
    }
}

/// `1 sample`, `3 samples`, etc.
pub fn plural_count(n: usize, singular_noun: &str) -> String {
    if n == 1 {
        format!("1 {singular_noun}")
    } else {
        format!("{n} {singular_noun}s")
    }
}

/// True for characters that must never reach a terminal raw: C0 controls
/// (including ESC, CR, LF and NUL), DEL, C1 controls (including the 8-bit CSI
/// U+009B), Unicode line/paragraph separators, and bidi embedding/override
/// controls.
fn is_unsafe_terminal_char(ch: char) -> bool {
    let code = ch as u32;
    code < 0x20
        || code == 0x7f
        || (0x80..=0x9f).contains(&code)
        || matches!(
            code,
            0x061c
                | 0x200e
                | 0x200f
                | 0x2028
                | 0x2029
                | 0x202a..=0x202e
                | 0x2066..=0x2069
        )
}

/// Makes `text` safe to echo into a terminal.
///
/// Unsafe control characters are replaced by their visible Rust escape
/// sequences (for example ESC becomes `\u{1b}`, LF becomes `\n`, NUL becomes
/// `\u{0}`), so untrusted text cannot inject ANSI sequences, forge lines, or
/// hide characters with bidi overrides. Printable text, including Unicode
/// names and emoji, is returned unchanged. The result never contains a raw
/// control character or NUL.
pub fn sanitize_terminal(text: &str) -> String {
    if !text.chars().any(is_unsafe_terminal_char) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        if is_unsafe_terminal_char(ch) {
            for escaped in ch.escape_default() {
                out.push(escaped);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Truncates to at most `max_chars` characters, appending `…` when shortened.
/// A `max_chars` of zero returns an empty string.
pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Returns the last `n` characters of `text` (used to fit sparklines into panes).
pub fn tail_chars(text: &str, n: usize) -> String {
    if n == 0 {
        return String::new();
    }
    let count = text.chars().count();
    if count <= n {
        return text.to_string();
    }
    text.chars().skip(count - n).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_human_readable() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1023), "1023 B");
        assert_eq!(format_bytes(1024), "1.0 KiB");
        assert_eq!(format_bytes(1536), "1.5 KiB");
        assert_eq!(format_bytes(1024 * 1024), "1.0 MiB");
        assert_eq!(format_bytes(12_884_901_888), "12.0 GiB");
        assert_eq!(format_bytes(1024 * 1024 - 1), "1.0 MiB");
        assert_eq!(format_bytes(u64::MAX), "16.0 EiB");
    }

    #[test]
    fn percent_formatting() {
        assert_eq!(format_percent(0.0), "0.0%");
        assert_eq!(format_percent(12.5), "12.5%");
        assert_eq!(format_percent(100.0), "100.0%");
        assert_eq!(format_percent(123.4), "123.4%");
        assert_eq!(format_percent(-3.0), "0.0%");
        assert_eq!(format_percent(f32::NAN), "0.0%");
        assert_eq!(format_percent(f32::INFINITY), "0.0%");
    }

    #[test]
    fn duration_formatting() {
        assert_eq!(format_duration(0), "0s");
        assert_eq!(format_duration(59), "59s");
        assert_eq!(format_duration(60), "1m 00s");
        assert_eq!(format_duration(3599), "59m 59s");
        assert_eq!(format_duration(3600), "1h 00m");
        assert_eq!(format_duration(3661), "1h 01m");
        assert_eq!(format_duration(86_400), "1d 00h");
        assert_eq!(format_duration(90_061), "1d 01h");
    }

    #[test]
    fn utc_datetime_formatting() {
        assert_eq!(format_datetime_utc(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(
            format_datetime_utc(1_700_000_000),
            "2023-11-14 22:13:20 UTC"
        );
        assert_eq!(format_clock_utc(1_700_000_000), "22:13:20");
        // Leap day.
        assert_eq!(
            format_datetime_utc(1_709_164_800),
            "2024-02-29 00:00:00 UTC"
        );
    }

    #[test]
    fn duration_parser_accepts_units_and_bare_seconds() {
        assert_eq!(parse_duration("60s").unwrap(), 60);
        assert_eq!(parse_duration(" 5M ").unwrap(), 300);
        assert_eq!(parse_duration("2h").unwrap(), 7_200);
        assert_eq!(parse_duration("1d").unwrap(), 86_400);
        assert_eq!(parse_duration("90").unwrap(), 90);
        assert_eq!(parse_duration("15sec").unwrap(), 15);
        assert_eq!(parse_duration("10 minutes").unwrap(), 600);
    }

    #[test]
    fn duration_parser_rejects_bad_input() {
        for bad in [
            "",
            "0s",
            "0",
            "abc",
            "5w",
            "-5s",
            "s",
            "5.5s",
            "99999999999999999999d",
        ] {
            assert!(parse_duration(bad).is_err(), "expected error for {bad:?}");
        }
    }

    #[test]
    fn age_handles_implausible_start_times() {
        let now = 1_700_000_000;
        assert_eq!(format_age(now, now - 300), "5m 00s");
        assert_eq!(format_age(now, now), "0s");
        assert_eq!(format_age(now, 0), "-");
        assert_eq!(format_age(now, 1_000_000), "-");
        assert_eq!(format_age(now, u64::MAX), "0s");
    }

    #[test]
    fn plural_counts() {
        assert_eq!(plural_count(0, "sample"), "0 samples");
        assert_eq!(plural_count(1, "sample"), "1 sample");
        assert_eq!(plural_count(2, "sample"), "2 samples");
    }

    #[test]
    fn terminal_sanitizer_escapes_ansi_newlines_and_controls() {
        let esc = char::from(27);
        let raw = format!("{esc}[31mPWNED{esc}[0m");
        let safe = sanitize_terminal(&raw);
        assert_eq!(safe, r"\u{1b}[31mPWNED\u{1b}[0m");
        assert!(!safe.chars().any(char::is_control));
        assert!(!safe.contains(esc));

        let multiline = format!("aa\nbb\rc\td{}e{}f", char::from(0), char::from(0x7f));
        let safe = sanitize_terminal(&multiline);
        assert_eq!(safe, r"aa\nbb\rc\td\u{0}e\u{7f}f");
        assert!(!safe.chars().any(char::is_control));

        // 8-bit CSI (U+009B) and bidi controls are escaped too.
        let tricky = format!(
            "x{}y{}z",
            char::from_u32(0x9b).unwrap(),
            char::from_u32(0x202e).unwrap()
        );
        let safe = sanitize_terminal(&tricky);
        assert_eq!(safe, r"x\u{9b}y\u{202e}z");
    }

    #[test]
    fn terminal_sanitizer_leaves_printable_unicode_alone() {
        for text in [
            "chrome.exe",
            "café",
            "应用",
            "😀 emoji",
            "Σίσυφος",
            "RTL עברית",
            "filter with spaces",
            "",
        ] {
            assert_eq!(sanitize_terminal(text), text);
        }
    }

    #[test]
    fn truncation_and_tail() {
        assert_eq!(truncate_chars("hello", 10), "hello");
        assert_eq!(truncate_chars("hello", 5), "hello");
        assert_eq!(truncate_chars("hello", 4), "hel…");
        assert_eq!(truncate_chars("hello", 0), "");
        assert_eq!(truncate_chars("héllo wörld", 6), "héllo…");
        assert_eq!(tail_chars("▁▂▃▄▅", 3), "▃▄▅");
        assert_eq!(tail_chars("abc", 10), "abc");
        assert_eq!(tail_chars("abc", 0), "");
    }
}
