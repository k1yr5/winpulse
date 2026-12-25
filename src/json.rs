//! Hand-rolled JSON value, serializer, parser and winpulse schema helpers.
//!
//! No serde: the crate keeps its dependency footprint at four crates.

use crate::history::{process_stats, HistorySample, ProcessSample, TrackedProcess};
use crate::model::{ProcessInfo, SystemMetrics};
use crate::sparkline::sparkline_scaled;
use crate::summary::Summary;

/// `2^63` as `f64` (exact). Floats at or above this cannot be represented as `i64`.
const I64_UPPER_EXCLUSIVE_F64: f64 = 9_223_372_036_854_775_808.0;
/// `2^64` as `f64` (exact). Floats at or above this cannot be represented as `u64`.
const U64_UPPER_EXCLUSIVE_F64: f64 = 18_446_744_073_709_551_616.0;
/// `2^53` as `f64` (exact). Beyond this magnitude not every integer fits in an `f64`.
const EXACT_INTEGER_F64_LIMIT: f64 = 9_007_199_254_740_992.0;

/// Returns `Some(f)` if `value` is exactly representable as an `f64`.
///
/// Integers above `i64::MAX` that survive the `u64 -> f64 -> u64` round trip
/// keep the legacy `Float` representation; values that would lose precision
/// use [`JsonValue::UInt`] so their digits are preserved exactly.
fn exact_f64_for_u64(value: u64) -> Option<f64> {
    let f = value as f64;
    if f < U64_UPPER_EXCLUSIVE_F64 && f as u64 == value {
        Some(f)
    } else {
        None
    }
}

/// A JSON value. Objects keep insertion order by storing key/value pairs.
///
/// `Int` holds signed 64-bit integers, `UInt` holds unsigned 64-bit integers
/// that do not fit in `i64` and cannot be represented exactly as `f64`, and
/// `Float` holds finite floating-point numbers.
#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Int(i64),
    UInt(u64),
    Float(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    /// Builds an object from string keys in a stable order.
    pub fn object(entries: Vec<(&str, JsonValue)>) -> Self {
        JsonValue::Object(
            entries
                .into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    }

    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            JsonValue::Object(entries) => entries
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            JsonValue::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            JsonValue::String(s) => Some(s),
            _ => None,
        }
    }

    /// Returns the value as an `i64` when it is integral and within `i64` range.
    ///
    /// Out-of-range floats (for example `2^63` or `1e30`) return `None`; they
    /// are never saturated to `i64::MAX`.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            JsonValue::Int(i) => Some(*i),
            JsonValue::UInt(u) => i64::try_from(*u).ok(),
            JsonValue::Float(f)
                if f.is_finite()
                    && f.fract() == 0.0
                    && *f >= i64::MIN as f64
                    && *f < I64_UPPER_EXCLUSIVE_F64 =>
            {
                Some(*f as i64)
            }
            _ => None,
        }
    }

    /// Non-negative integer accessor. Floats are accepted only when integral
    /// and strictly below `2^64` (so the cast can never saturate).
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            JsonValue::Int(i) if *i >= 0 => Some(*i as u64),
            JsonValue::UInt(u) => Some(*u),
            JsonValue::Float(f)
                if f.is_finite()
                    && *f >= 0.0
                    && f.fract() == 0.0
                    && *f < U64_UPPER_EXCLUSIVE_F64 =>
            {
                Some(*f as u64)
            }
            _ => None,
        }
    }

    pub fn as_u32(&self) -> Option<u32> {
        self.as_u64().and_then(|v| u32::try_from(v).ok())
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            JsonValue::Int(i) => Some(*i as f64),
            JsonValue::UInt(u) => Some(*u as f64),
            JsonValue::Float(f) if f.is_finite() => Some(*f),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            JsonValue::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&[(String, JsonValue)]> {
        match self {
            JsonValue::Object(entries) => Some(entries),
            _ => None,
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, JsonValue::Null)
    }

    /// Serializes to compact JSON. Non-finite floats become `null`.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        write_json(self, &mut out);
        out
    }
}

impl From<bool> for JsonValue {
    fn from(v: bool) -> Self {
        JsonValue::Bool(v)
    }
}

impl From<i64> for JsonValue {
    fn from(v: i64) -> Self {
        JsonValue::Int(v)
    }
}

impl From<i32> for JsonValue {
    fn from(v: i32) -> Self {
        JsonValue::Int(v as i64)
    }
}

impl From<u32> for JsonValue {
    fn from(v: u32) -> Self {
        JsonValue::Int(v as i64)
    }
}

impl From<u64> for JsonValue {
    /// Converts a `u64` without losing precision.
    ///
    /// Values up to `i64::MAX` become `Int`. Larger values that are exactly
    /// representable as `f64` become `Float` (serialized with exact integer
    /// digits); all other values become `UInt`, whose digits are always emitted
    /// verbatim. Every `u64` therefore serializes as its exact decimal digits.
    fn from(v: u64) -> Self {
        if v <= i64::MAX as u64 {
            JsonValue::Int(v as i64)
        } else if let Some(f) = exact_f64_for_u64(v) {
            JsonValue::Float(f)
        } else {
            JsonValue::UInt(v)
        }
    }
}

impl From<usize> for JsonValue {
    fn from(v: usize) -> Self {
        JsonValue::from(v as u64)
    }
}

impl From<f64> for JsonValue {
    fn from(v: f64) -> Self {
        if v.is_finite() {
            JsonValue::Float(v)
        } else {
            JsonValue::Null
        }
    }
}

impl From<f32> for JsonValue {
    fn from(v: f32) -> Self {
        JsonValue::from(v as f64)
    }
}

impl From<&str> for JsonValue {
    fn from(v: &str) -> Self {
        JsonValue::String(v.to_string())
    }
}

impl From<String> for JsonValue {
    fn from(v: String) -> Self {
        JsonValue::String(v)
    }
}

impl From<&String> for JsonValue {
    fn from(v: &String) -> Self {
        JsonValue::String(v.clone())
    }
}

/// Escapes `s` as a quoted JSON string.
pub fn escape_json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    write_escaped_string(s, &mut out);
    out
}

fn write_escaped_string(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write_json(value: &JsonValue, out: &mut String) {
    match value {
        JsonValue::Null => out.push_str("null"),
        JsonValue::Bool(true) => out.push_str("true"),
        JsonValue::Bool(false) => out.push_str("false"),
        JsonValue::Int(i) => {
            use std::fmt::Write;
            let _ = write!(out, "{i}");
        }
        JsonValue::UInt(u) => {
            use std::fmt::Write;
            let _ = write!(out, "{u}");
        }
        JsonValue::Float(f) => {
            if !f.is_finite() {
                out.push_str("null");
            } else if f.fract() == 0.0
                && *f >= EXACT_INTEGER_F64_LIMIT
                && *f < U64_UPPER_EXCLUSIVE_F64
            {
                use std::fmt::Write;
                // Large non-negative integral floats are emitted as their exact
                // integer value. Rust's shortest-roundtrip Display can print
                // 2^63 as "9223372036854776000", which is a different integer.
                let _ = write!(out, "{}", *f as u64);
            } else {
                use std::fmt::Write;
                // Rust's Display for f64 emits the shortest round-tripping decimal,
                // which is always valid JSON (no NaN/inf here).
                let _ = write!(out, "{f}");
            }
        }
        JsonValue::String(s) => write_escaped_string(s, out),
        JsonValue::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json(item, out);
            }
            out.push(']');
        }
        JsonValue::Object(entries) => {
            out.push('{');
            for (i, (key, value)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_escaped_string(key, out);
                out.push(':');
                write_json(value, out);
            }
            out.push('}');
        }
    }
}

const MAX_DEPTH: usize = 128;

/// Parses a complete JSON document. Trailing non-whitespace data is an error.
pub fn parse_json(input: &str) -> Result<JsonValue, String> {
    let mut parser = Parser {
        input,
        bytes: input.as_bytes(),
        pos: 0,
    };
    parser.skip_ws();
    if parser.pos >= parser.bytes.len() {
        return Err("unexpected end of JSON input".to_string());
    }
    let value = parser.parse_value(0)?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err(format!("unexpected trailing data at byte {}", parser.pos));
    }
    Ok(value)
}

struct Parser<'a> {
    input: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\n' | b'\r') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonValue, String> {
        if depth > MAX_DEPTH {
            return Err("JSON nesting is too deep".to_string());
        }
        self.skip_ws();
        let Some(b) = self.peek() else {
            return Err("unexpected end of JSON input".to_string());
        };
        match b {
            b'{' => self.parse_object(depth),
            b'[' => self.parse_array(depth),
            b'"' => Ok(JsonValue::String(self.parse_string()?)),
            b't' => {
                self.expect_literal("true")?;
                Ok(JsonValue::Bool(true))
            }
            b'f' => {
                self.expect_literal("false")?;
                Ok(JsonValue::Bool(false))
            }
            b'n' => {
                self.expect_literal("null")?;
                Ok(JsonValue::Null)
            }
            b'-' | b'0'..=b'9' => self.parse_number(),
            other => Err(format!(
                "unexpected character 0x{other:02x} at byte {}",
                self.pos
            )),
        }
    }

    fn expect_literal(&mut self, literal: &str) -> Result<(), String> {
        if self.input[self.pos..].starts_with(literal) {
            self.pos += literal.len();
            Ok(())
        } else {
            Err(format!("invalid literal at byte {}", self.pos))
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonValue, String> {
        self.pos += 1; // '{'
        self.skip_ws();
        let mut entries = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(entries));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(format!("expected object key string at byte {}", self.pos));
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(format!(
                    "expected ':' after object key at byte {}",
                    self.pos
                ));
            }
            self.pos += 1;
            let value = self.parse_value(depth + 1)?;
            entries.push((key, value));
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                    self.skip_ws();
                    if self.peek() == Some(b'}') {
                        return Err(format!("trailing comma in object at byte {}", self.pos));
                    }
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(entries));
                }
                Some(other) => {
                    return Err(format!(
                        "expected ',' or '}}' but found 0x{other:02x} at byte {}",
                        self.pos
                    ))
                }
                None => return Err("unterminated object".to_string()),
            }
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonValue, String> {
        self.pos += 1; // '['
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            let value = self.parse_value(depth + 1)?;
            items.push(value);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                    self.skip_ws();
                    if self.peek() == Some(b']') {
                        return Err(format!("trailing comma in array at byte {}", self.pos));
                    }
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                Some(other) => {
                    return Err(format!(
                        "expected ',' or ']' but found 0x{other:02x} at byte {}",
                        self.pos
                    ))
                }
                None => return Err("unterminated array".to_string()),
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        debug_assert_eq!(self.peek(), Some(b'"'));
        self.pos += 1;
        let mut out = String::new();
        let mut chunk_start = self.pos;
        loop {
            let Some(b) = self.peek() else {
                return Err("unterminated string".to_string());
            };
            match b {
                b'"' => {
                    out.push_str(&self.input[chunk_start..self.pos]);
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    out.push_str(&self.input[chunk_start..self.pos]);
                    self.pos += 1;
                    let Some(esc) = self.peek() else {
                        return Err("unterminated escape sequence".to_string());
                    };
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{08}'),
                        b'f' => out.push('\u{0C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => out.push(self.parse_unicode_escape()?),
                        other => {
                            return Err(format!(
                                "invalid escape sequence '\\x{other:02x}' at byte {}",
                                self.pos - 1
                            ))
                        }
                    }
                    chunk_start = self.pos;
                }
                0x00..=0x1F => {
                    return Err(format!(
                        "unescaped control character in string at byte {}",
                        self.pos
                    ))
                }
                _ => self.pos += 1,
            }
        }
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        if self.pos + 4 > self.bytes.len() {
            return Err("incomplete \\u escape".to_string());
        }
        let mut value: u16 = 0;
        for i in 0..4 {
            let b = self.bytes[self.pos + i];
            let digit = match b {
                b'0'..=b'9' => b - b'0',
                b'a'..=b'f' => b - b'a' + 10,
                b'A'..=b'F' => b - b'A' + 10,
                _ => {
                    return Err(format!(
                        "invalid hex digit in \\u escape at byte {}",
                        self.pos + i
                    ))
                }
            };
            value = (value << 4) | digit as u16;
        }
        self.pos += 4;
        Ok(value)
    }

    fn parse_unicode_escape(&mut self) -> Result<char, String> {
        let first = self.parse_hex4()?;
        let code: u32 = if (0xD800..=0xDBFF).contains(&first) {
            if self.pos + 2 > self.bytes.len()
                || self.bytes[self.pos] != b'\\'
                || self.bytes[self.pos + 1] != b'u'
            {
                return Err(format!(
                    "unpaired high surrogate \\u{first:04X} at byte {}",
                    self.pos
                ));
            }
            self.pos += 2;
            let second = self.parse_hex4()?;
            if !(0xDC00..=0xDFFF).contains(&second) {
                return Err(format!(
                    "invalid low surrogate \\u{second:04X} after \\u{first:04X}"
                ));
            }
            0x10000 + (((first as u32 - 0xD800) << 10) | (second as u32 - 0xDC00))
        } else if (0xDC00..=0xDFFF).contains(&first) {
            return Err(format!("unpaired low surrogate \\u{first:04X}"));
        } else {
            first as u32
        };
        char::from_u32(code).ok_or_else(|| format!("invalid Unicode code point U+{code:04X}"))
    }

    fn parse_number(&mut self) -> Result<JsonValue, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(format!("leading zero in number at byte {start}"));
                }
            }
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(format!("invalid number at byte {start}")),
        }

        let mut is_float = false;
        if self.peek() == Some(b'.') {
            is_float = true;
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(format!(
                    "expected digit after decimal point at byte {}",
                    self.pos
                ));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e') | Some(b'E')) {
            is_float = true;
            self.pos += 1;
            if matches!(self.peek(), Some(b'+') | Some(b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(format!("expected exponent digits at byte {}", self.pos));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }

        let raw = &self.input[start..self.pos];
        if !is_float {
            if let Ok(i) = raw.parse::<i64>() {
                return Ok(JsonValue::Int(i));
            }
            if !raw.starts_with('-') {
                if let Ok(u) = raw.parse::<u64>() {
                    // Keep legacy Float for values exactly representable as f64;
                    // values that would lose precision become exact UInts.
                    return Ok(match exact_f64_for_u64(u) {
                        Some(f) => JsonValue::Float(f),
                        None => JsonValue::UInt(u),
                    });
                }
            }
        }
        let f: f64 = raw
            .parse()
            .map_err(|_| format!("invalid number '{raw}' at byte {start}"))?;
        if !f.is_finite() {
            return Err(format!("number '{raw}' is out of range"));
        }
        Ok(JsonValue::Float(f))
    }
}

/// Rounds a float to two decimals for cleaner JSON/sparkline-facing output.
pub fn round2_f64(value: f64) -> f64 {
    if value.is_finite() {
        (value * 100.0).round() / 100.0
    } else {
        0.0
    }
}

/// Rounds an `f32` (CPU percent) to two decimals as `f64`.
pub fn round2(value: f32) -> f64 {
    round2_f64(value as f64)
}

fn opt_string(value: &Option<String>) -> JsonValue {
    value
        .as_ref()
        .map(|s| JsonValue::String(s.clone()))
        .unwrap_or(JsonValue::Null)
}

/// Serializes a process row. Field order is stable.
///
/// Fields: `pid`, `ppid`, `name`, `exe`, `cmdline`, `status`, `cpu_percent`,
/// `memory_bytes`, `start_time`, `user`.
pub fn process_to_json(process: &ProcessInfo) -> JsonValue {
    JsonValue::Object(vec![
        ("pid".to_string(), JsonValue::from(process.pid)),
        (
            "ppid".to_string(),
            process.ppid.map(JsonValue::from).unwrap_or(JsonValue::Null),
        ),
        ("name".to_string(), JsonValue::from(process.name.clone())),
        ("exe".to_string(), opt_string(&process.exe)),
        (
            "cmdline".to_string(),
            JsonValue::Array(
                process
                    .cmdline
                    .iter()
                    .cloned()
                    .map(JsonValue::from)
                    .collect(),
            ),
        ),
        (
            "status".to_string(),
            JsonValue::from(process.status.clone()),
        ),
        (
            "cpu_percent".to_string(),
            JsonValue::Float(round2(process.cpu_percent)),
        ),
        (
            "memory_bytes".to_string(),
            JsonValue::from(process.memory_bytes),
        ),
        (
            "start_time".to_string(),
            JsonValue::from(process.start_time),
        ),
        ("user".to_string(), opt_string(&process.user)),
    ])
}

/// Serializes system-level metrics.
pub fn system_to_json(system: &SystemMetrics) -> JsonValue {
    JsonValue::object(vec![
        ("cpu_percent", JsonValue::Float(round2(system.cpu_percent))),
        ("mem_used_bytes", JsonValue::from(system.mem_used_bytes)),
        ("mem_total_bytes", JsonValue::from(system.mem_total_bytes)),
        (
            "mem_percent",
            JsonValue::Float(round2(system.mem_percent())),
        ),
        ("process_count", JsonValue::from(system.process_count)),
        ("uptime_seconds", JsonValue::from(system.uptime_seconds)),
    ])
}

/// Serializes one tracked process entry inside a history sample.
pub fn tracked_to_json(tracked: &TrackedProcess) -> JsonValue {
    JsonValue::object(vec![
        ("pid", JsonValue::from(tracked.pid)),
        ("name", JsonValue::from(tracked.name.clone())),
        ("cpu_percent", JsonValue::Float(round2(tracked.cpu_percent))),
        ("memory_bytes", JsonValue::from(tracked.memory_bytes)),
    ])
}

/// Serializes a history sample. This is exactly one line of `history.jsonl`.
///
/// Fields: `ts`, `cpu_percent`, `mem_used_bytes`, `mem_total_bytes`,
/// `process_count`, `tracked`.
pub fn sample_to_json(sample: &HistorySample) -> JsonValue {
    JsonValue::Object(vec![
        ("ts".to_string(), JsonValue::from(sample.timestamp)),
        (
            "cpu_percent".to_string(),
            JsonValue::Float(round2(sample.cpu_percent)),
        ),
        (
            "mem_used_bytes".to_string(),
            JsonValue::from(sample.mem_used_bytes),
        ),
        (
            "mem_total_bytes".to_string(),
            JsonValue::from(sample.mem_total_bytes),
        ),
        (
            "process_count".to_string(),
            JsonValue::from(sample.process_count),
        ),
        (
            "tracked".to_string(),
            JsonValue::Array(sample.tracked.iter().map(tracked_to_json).collect()),
        ),
    ])
}

fn field<'a>(obj: &'a [(String, JsonValue)], key: &str) -> Result<&'a JsonValue, String> {
    obj.iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v)
        .ok_or_else(|| format!("missing field '{key}'"))
}

fn get_u64(obj: &[(String, JsonValue)], key: &str) -> Result<u64, String> {
    field(obj, key)?
        .as_u64()
        .ok_or_else(|| format!("field '{key}' must be a non-negative integer"))
}

fn get_u32(obj: &[(String, JsonValue)], key: &str) -> Result<u32, String> {
    field(obj, key)?
        .as_u32()
        .ok_or_else(|| format!("field '{key}' must be a non-negative 32-bit integer"))
}

fn get_f32(obj: &[(String, JsonValue)], key: &str) -> Result<f32, String> {
    let value = field(obj, key)?
        .as_f64()
        .ok_or_else(|| format!("field '{key}' must be a number"))?;
    Ok(value as f32)
}

fn get_string(obj: &[(String, JsonValue)], key: &str) -> Result<String, String> {
    field(obj, key)?
        .as_str()
        .map(ToOwned::to_owned)
        .ok_or_else(|| format!("field '{key}' must be a string"))
}

/// Converts a parsed JSON value into a [`HistorySample`].
pub fn sample_from_json(value: &JsonValue) -> Result<HistorySample, String> {
    let obj = value
        .as_object()
        .ok_or_else(|| "history sample must be a JSON object".to_string())?;

    let timestamp = get_u64(obj, "ts")?;
    let cpu_percent = get_f32(obj, "cpu_percent")?;
    let mem_used_bytes = get_u64(obj, "mem_used_bytes")?;
    let mem_total_bytes = get_u64(obj, "mem_total_bytes")?;
    let process_count = get_u64(obj, "process_count")? as usize;

    let tracked_values = field(obj, "tracked")?
        .as_array()
        .ok_or_else(|| "field 'tracked' must be an array".to_string())?;
    let mut tracked = Vec::with_capacity(tracked_values.len());
    for item in tracked_values {
        let entry = item
            .as_object()
            .ok_or_else(|| "tracked entry must be a JSON object".to_string())?;
        tracked.push(TrackedProcess {
            pid: get_u32(entry, "pid")?,
            name: get_string(entry, "name")?,
            cpu_percent: get_f32(entry, "cpu_percent")?,
            memory_bytes: get_u64(entry, "memory_bytes")?,
        });
    }

    Ok(HistorySample {
        timestamp,
        cpu_percent,
        mem_used_bytes,
        mem_total_bytes,
        process_count,
        tracked,
    })
}

/// Parses one JSONL history line.
pub fn parse_sample(line: &str) -> Result<HistorySample, String> {
    sample_from_json(&parse_json(line)?)
}

fn option_u64(value: Option<u64>) -> JsonValue {
    value.map(JsonValue::from).unwrap_or(JsonValue::Null)
}

/// JSON document for `winpulse history --json` (system scope).
pub fn system_history_to_json(samples: &[HistorySample]) -> JsonValue {
    let cpu_values: Vec<f64> = samples
        .iter()
        .map(|s| {
            if s.cpu_percent.is_finite() && s.cpu_percent > 0.0 {
                (s.cpu_percent as f64).min(100.0)
            } else {
                0.0
            }
        })
        .collect();
    let mem_values: Vec<f64> = samples
        .iter()
        .map(|s| (s.mem_percent() as f64).clamp(0.0, 100.0))
        .collect();

    JsonValue::object(vec![
        ("scope", JsonValue::from("system")),
        ("pid", JsonValue::Null),
        ("count", JsonValue::from(samples.len())),
        ("from_ts", option_u64(samples.first().map(|s| s.timestamp))),
        ("to_ts", option_u64(samples.last().map(|s| s.timestamp))),
        (
            "sparkline_cpu",
            JsonValue::from(sparkline_scaled(&cpu_values, Some(100.0))),
        ),
        (
            "sparkline_mem",
            JsonValue::from(sparkline_scaled(&mem_values, Some(100.0))),
        ),
        (
            "samples",
            JsonValue::Array(samples.iter().map(sample_to_json).collect()),
        ),
    ])
}

/// JSON document for `winpulse history <pid> --json` (process scope).
pub fn process_history_to_json(pid: u32, points: &[ProcessSample]) -> JsonValue {
    let name = points.last().map(|p| p.name.clone()).unwrap_or_default();
    let cpu_values: Vec<f64> = points
        .iter()
        .map(|p| {
            if p.cpu_percent.is_finite() && p.cpu_percent > 0.0 {
                p.cpu_percent as f64
            } else {
                0.0
            }
        })
        .collect();
    let mem_values: Vec<f64> = points.iter().map(|p| p.memory_bytes as f64).collect();
    let stats = process_stats(points);

    let samples_json: Vec<JsonValue> = points
        .iter()
        .map(|p| {
            JsonValue::object(vec![
                ("ts", JsonValue::from(p.timestamp)),
                ("name", JsonValue::from(p.name.clone())),
                ("cpu_percent", JsonValue::Float(round2(p.cpu_percent))),
                ("memory_bytes", JsonValue::from(p.memory_bytes)),
            ])
        })
        .collect();

    let mut entries = vec![
        ("scope", JsonValue::from("process")),
        ("pid", JsonValue::from(pid)),
        ("name", JsonValue::from(name)),
        ("count", JsonValue::from(points.len())),
        ("from_ts", option_u64(points.first().map(|p| p.timestamp))),
        ("to_ts", option_u64(points.last().map(|p| p.timestamp))),
        (
            "sparkline_cpu",
            JsonValue::from(sparkline_scaled(&cpu_values, None)),
        ),
        (
            "sparkline_memory",
            JsonValue::from(sparkline_scaled(&mem_values, None)),
        ),
    ];
    if let Some(stats) = stats {
        entries.push((
            "avg_cpu_percent",
            JsonValue::Float(round2_f64(stats.avg_cpu_percent)),
        ));
        entries.push((
            "peak_cpu_percent",
            JsonValue::Float(round2(stats.peak_cpu_percent)),
        ));
        entries.push(("avg_memory_bytes", JsonValue::from(stats.avg_memory_bytes)));
        entries.push((
            "peak_memory_bytes",
            JsonValue::from(stats.peak_memory_bytes),
        ));
    } else {
        entries.push(("avg_cpu_percent", JsonValue::Null));
        entries.push(("peak_cpu_percent", JsonValue::Null));
        entries.push(("avg_memory_bytes", JsonValue::Null));
        entries.push(("peak_memory_bytes", JsonValue::Null));
    }
    entries.push(("samples", JsonValue::Array(samples_json)));
    JsonValue::Object(
        entries
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

/// JSON document for `winpulse summary --json`.
pub fn summary_to_json(summary: &Summary) -> JsonValue {
    let system = JsonValue::object(vec![
        (
            "cpu",
            JsonValue::object(vec![
                ("avg", JsonValue::Float(round2_f64(summary.cpu.avg))),
                ("min", JsonValue::Float(round2_f64(summary.cpu.min))),
                ("peak", JsonValue::Float(round2_f64(summary.cpu.peak))),
                ("last", JsonValue::Float(round2_f64(summary.cpu.last))),
            ]),
        ),
        (
            "memory",
            JsonValue::object(vec![
                (
                    "avg_percent",
                    JsonValue::Float(round2_f64(summary.memory.avg_percent)),
                ),
                (
                    "peak_percent",
                    JsonValue::Float(round2_f64(summary.memory.peak_percent)),
                ),
                (
                    "avg_used_bytes",
                    JsonValue::from(summary.memory.avg_used_bytes),
                ),
                (
                    "peak_used_bytes",
                    JsonValue::from(summary.memory.peak_used_bytes),
                ),
                (
                    "last_used_bytes",
                    JsonValue::from(summary.memory.last_used_bytes),
                ),
                ("total_bytes", JsonValue::from(summary.memory.total_bytes)),
            ]),
        ),
        (
            "process_count",
            JsonValue::object(vec![
                (
                    "avg",
                    JsonValue::Float(round2_f64(summary.process_count_avg)),
                ),
                ("peak", JsonValue::from(summary.process_count_peak)),
            ]),
        ),
        (
            "sparkline_cpu",
            JsonValue::from(summary.cpu_sparkline.clone()),
        ),
        (
            "sparkline_mem",
            JsonValue::from(summary.mem_sparkline.clone()),
        ),
    ]);

    let processes: Vec<JsonValue> = summary
        .processes
        .iter()
        .map(|p| {
            JsonValue::object(vec![
                ("pid", JsonValue::from(p.pid)),
                ("name", JsonValue::from(p.name.clone())),
                ("samples", JsonValue::from(p.samples)),
                (
                    "avg_cpu_percent",
                    JsonValue::Float(round2_f64(p.avg_cpu_percent)),
                ),
                (
                    "peak_cpu_percent",
                    JsonValue::Float(round2(p.peak_cpu_percent)),
                ),
                ("avg_memory_bytes", JsonValue::from(p.avg_memory_bytes)),
                ("peak_memory_bytes", JsonValue::from(p.peak_memory_bytes)),
            ])
        })
        .collect();

    JsonValue::object(vec![
        ("window_seconds", JsonValue::from(summary.window_seconds)),
        ("from_ts", JsonValue::from(summary.from_ts)),
        ("to_ts", JsonValue::from(summary.to_ts)),
        ("samples", JsonValue::from(summary.sample_count)),
        ("system", system),
        ("processes", JsonValue::Array(processes)),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{ProcessSample, TrackedProcess};
    use crate::summary::summarize;

    fn sample_fixture() -> HistorySample {
        HistorySample {
            timestamp: 1_700_000_000,
            cpu_percent: 12.5,
            mem_used_bytes: 8_589_934_592,
            mem_total_bytes: 17_179_869_184,
            process_count: 212,
            tracked: vec![TrackedProcess {
                pid: 4242,
                name: "chrome.exe".to_string(),
                cpu_percent: 4.25,
                memory_bytes: 536_870_912,
            }],
        }
    }

    #[test]
    fn serializes_scalars_arrays_objects_in_order() {
        let value = JsonValue::object(vec![
            ("null", JsonValue::Null),
            ("yes", JsonValue::Bool(true)),
            ("no", JsonValue::Bool(false)),
            ("int", JsonValue::from(-42)),
            ("big", JsonValue::from(9_000_000_000u64)),
            ("float", JsonValue::from(1.5)),
            (
                "array",
                JsonValue::Array(vec![JsonValue::from(1), JsonValue::from("two")]),
            ),
        ]);
        assert_eq!(
            value.to_json(),
            r#"{"null":null,"yes":true,"no":false,"int":-42,"big":9000000000,"float":1.5,"array":[1,"two"]}"#
        );
    }

    #[test]
    fn non_finite_floats_serialize_as_null() {
        assert_eq!(JsonValue::Float(f64::NAN).to_json(), "null");
        assert_eq!(JsonValue::Float(f64::INFINITY).to_json(), "null");
        assert_eq!(JsonValue::from(f64::NAN).to_json(), "null");
        assert_eq!(JsonValue::from(f64::NEG_INFINITY).to_json(), "null");
    }

    #[test]
    fn escapes_strings() {
        let raw = "C:\\Program Files\\app \"quoted\"\nline\ttab\u{0001}café 😀";
        let escaped = escape_json_string(raw);
        assert_eq!(
            escaped,
            r#""C:\\Program Files\\app \"quoted\"\nline\ttab\u0001café 😀""#
        );
        assert_eq!(
            parse_json(&escaped).unwrap(),
            JsonValue::String(raw.to_string())
        );
    }

    #[test]
    fn parser_reads_values_and_escapes() {
        let v = parse_json(
            r#" { "a": [1, -2, 3.5, 1e3, true, false, null], "s": "hi\n\u0041\uD83D\uDE00\/" } "#,
        )
        .unwrap();
        assert_eq!(v.get("a").unwrap().as_array().unwrap().len(), 7);
        assert_eq!(
            v.get("a").unwrap().as_array().unwrap()[2].as_f64(),
            Some(3.5)
        );
        assert_eq!(
            v.get("a").unwrap().as_array().unwrap()[3].as_f64(),
            Some(1000.0)
        );
        assert_eq!(
            v.get("a").unwrap().as_array().unwrap()[4].as_bool(),
            Some(true)
        );
        assert!(v.get("a").unwrap().as_array().unwrap()[6].is_null());
        assert_eq!(
            v.get("s").unwrap().as_str(),
            Some("hi\nA😀/"),
            "unicode escapes and surrogate pairs decode"
        );
    }

    #[test]
    fn parser_rejects_malformed_input() {
        for bad in [
            "",
            "{",
            "[1,]",
            r#"{"a":1,}"#,
            r#"{"a" 1}"#,
            "{a:1}",
            "01",
            "1.",
            "1e",
            "-",
            r#""unterminated"#,
            r#""\q""#,
            r#""\u12""#,
            r#""\uD800""#,
            r#""\uDC00""#,
            "tru",
            "{} extra",
            "\"line\nbreak\"",
            "1e999",
        ] {
            assert!(parse_json(bad).is_err(), "expected parse error for {bad:?}");
        }
    }

    #[test]
    fn parser_handles_empty_containers_and_ints_beyond_i64_as_float() {
        assert_eq!(parse_json("[[],{}]").unwrap().to_json(), "[[],{}]");
        let huge = parse_json("9223372036854775808").unwrap();
        assert_eq!(huge, JsonValue::Float(9223372036854775808.0));
    }

    #[test]
    fn u64_above_i64_max_serializes_exactly_and_roundtrips() {
        for v in [
            9_223_372_036_854_775_809u64,
            u64::MAX,
            9_223_372_036_854_775_808u64,
            18_000_000_000_000_000_000u64,
        ] {
            let j = JsonValue::from(v);
            let text = j.to_json();
            assert_eq!(text, v.to_string(), "exact digits for {v}");
            let back = parse_json(&text).unwrap();
            assert_eq!(back.as_u64(), Some(v), "parse back for {v}: {back:?}");
            assert_eq!(back.to_json(), v.to_string());
            assert_eq!(back, j, "roundtrip equality for {v}");
        }

        // A crafted history sample above i64::MAX keeps every digit.
        let line = r#"{"ts":1,"cpu_percent":1,"mem_used_bytes":10,"mem_total_bytes":100,"process_count":1,"tracked":[{"pid":7,"name":"big.exe","cpu_percent":1,"memory_bytes":9223372036854775809}]}"#;
        let sample = parse_sample(line).unwrap();
        assert_eq!(sample.tracked[0].memory_bytes, 9_223_372_036_854_775_809);
        let out = sample_to_json(&sample).to_json();
        assert!(
            out.contains(r#""memory_bytes":9223372036854775809"#),
            "{out}"
        );
        assert_eq!(parse_sample(&out).unwrap(), sample);

        let big = ProcessInfo::new(1, None, "big.exe")
            .with_memory(u64::MAX)
            .with_start_time(u64::MAX);
        let pj = process_to_json(&big).to_json();
        assert!(
            pj.contains(r#""memory_bytes":18446744073709551615"#),
            "{pj}"
        );
        assert!(pj.contains(r#""start_time":18446744073709551615"#), "{pj}");

        // Values exactly representable as f64 keep the legacy Float variant,
        // but still serialize with exact integer digits.
        assert_eq!(
            parse_json("9223372036854775808").unwrap(),
            JsonValue::Float(9_223_372_036_854_775_808.0)
        );
        assert_eq!(
            JsonValue::Float(9_223_372_036_854_775_808.0).to_json(),
            "9223372036854775808"
        );
        // Non-representable integers become exact UInts.
        assert_eq!(
            parse_json("9223372036854775809").unwrap(),
            JsonValue::UInt(9_223_372_036_854_775_809)
        );
        assert_eq!(
            parse_json("18446744073709551615").unwrap(),
            JsonValue::UInt(u64::MAX)
        );
        // Beyond u64 the parser still falls back to Float.
        assert!(matches!(
            parse_json("18446744073709551616").unwrap(),
            JsonValue::Float(_)
        ));
    }

    #[test]
    fn integer_accessors_reject_out_of_range_values_instead_of_saturating() {
        assert_eq!(JsonValue::Float(I64_UPPER_EXCLUSIVE_F64).as_i64(), None);
        assert_eq!(JsonValue::Float(1e30).as_i64(), None);
        assert_eq!(JsonValue::Float(f64::INFINITY).as_i64(), None);
        assert_eq!(JsonValue::Float(i64::MIN as f64).as_i64(), Some(i64::MIN));
        assert_eq!(JsonValue::Float(5.0).as_i64(), Some(5));
        assert_eq!(JsonValue::UInt(u64::MAX).as_i64(), None);
        assert_eq!(JsonValue::UInt(42).as_i64(), Some(42));
        assert_eq!(JsonValue::UInt(u64::MAX).as_u64(), Some(u64::MAX));
        assert_eq!(JsonValue::UInt(u64::MAX).as_u32(), None);
        assert_eq!(JsonValue::UInt(7).as_u32(), Some(7));
        assert_eq!(JsonValue::UInt(7).as_f64(), Some(7.0));
        assert_eq!(JsonValue::Float(U64_UPPER_EXCLUSIVE_F64).as_u64(), None);
        assert_eq!(parse_json("9223372036854775808").unwrap().as_i64(), None);
        assert_eq!(
            parse_json("18446744073709551615").unwrap().as_u64(),
            Some(u64::MAX)
        );
        assert_eq!(parse_json("18446744073709551615").unwrap().as_i64(), None);
    }

    #[test]
    fn process_json_has_expected_fields_and_null_options() {
        let p = ProcessInfo::new(77, None, "worker.exe")
            .with_cpu(12.345)
            .with_memory(4096)
            .with_cmdline(["worker.exe", "--flag"])
            .with_start_time(1000);
        let json = process_to_json(&p).to_json();
        assert!(json.contains(r#""pid":77"#));
        assert!(json.contains(r#""ppid":null"#));
        assert!(json.contains(r#""exe":null"#));
        assert!(json.contains(r#""user":null"#));
        assert!(json.contains(r#""cmdline":["worker.exe","--flag"]"#));
        assert!(json.contains(r#""cpu_percent":12.35"#));
        assert!(json.contains(r#""memory_bytes":4096"#));

        let parsed = parse_json(&json).unwrap();
        assert_eq!(parsed.get("pid").unwrap().as_u32(), Some(77));
        assert_eq!(parsed.get("name").unwrap().as_str(), Some("worker.exe"));
        assert!(parsed.get("ppid").unwrap().is_null());
    }

    #[test]
    fn sample_roundtrips_through_jsonl() {
        let sample = sample_fixture();
        let line = sample_to_json(&sample).to_json();
        assert!(!line.contains('\n'));
        let parsed = parse_sample(&line).unwrap();
        assert_eq!(parsed, sample);
        assert!(parse_sample("not json").is_err());
        assert!(parse_sample(r#"{"ts":1}"#).is_err());
    }

    #[test]
    fn history_documents_have_sparklines_and_samples() {
        let s1 = sample_fixture();
        let mut s2 = s1.clone();
        s2.timestamp = 1_700_000_001;
        s2.cpu_percent = 50.0;
        s2.tracked[0].cpu_percent = 10.0;
        s2.tracked[0].memory_bytes = 600_000_000;
        let samples = vec![s1, s2];

        let sys = system_history_to_json(&samples);
        assert_eq!(sys.get("scope").unwrap().as_str(), Some("system"));
        assert_eq!(sys.get("count").unwrap().as_u64(), Some(2));
        assert_eq!(
            sys.get("sparkline_cpu")
                .unwrap()
                .as_str()
                .unwrap()
                .chars()
                .count(),
            2
        );
        assert_eq!(sys.get("samples").unwrap().as_array().unwrap().len(), 2);
        assert!(parse_json(&sys.to_json()).is_ok());

        let points: Vec<ProcessSample> = samples
            .iter()
            .enumerate()
            .map(|(i, s)| ProcessSample {
                timestamp: s.timestamp,
                name: "chrome.exe".to_string(),
                cpu_percent: s.tracked[0].cpu_percent,
                memory_bytes: s.tracked[0].memory_bytes + i as u64,
            })
            .collect();
        let proc_json = process_history_to_json(4242, &points);
        assert_eq!(proc_json.get("scope").unwrap().as_str(), Some("process"));
        assert_eq!(proc_json.get("pid").unwrap().as_u32(), Some(4242));
        assert_eq!(proc_json.get("name").unwrap().as_str(), Some("chrome.exe"));
        assert_eq!(proc_json.get("count").unwrap().as_u64(), Some(2));
        assert_eq!(
            proc_json.get("samples").unwrap().as_array().unwrap().len(),
            2
        );
        assert!(
            proc_json
                .get("sparkline_cpu")
                .unwrap()
                .as_str()
                .unwrap()
                .chars()
                .count()
                == 2
        );
        assert!(parse_json(&proc_json.to_json()).is_ok());
    }

    #[test]
    fn summary_json_matches_summary_numbers() {
        let s1 = sample_fixture();
        let mut s2 = s1.clone();
        s2.timestamp = s1.timestamp + 10;
        s2.cpu_percent = 30.0;
        let summary = summarize(&[s1.clone(), s2.clone()], 60, s2.timestamp, 5).unwrap();
        let value = summary_to_json(&summary);
        let text = value.to_json();
        let parsed = parse_json(&text).unwrap();
        assert_eq!(parsed.get("samples").unwrap().as_u64(), Some(2));
        assert_eq!(parsed.get("window_seconds").unwrap().as_u64(), Some(60));
        let cpu = parsed.get("system").unwrap().get("cpu").unwrap();
        assert_eq!(cpu.get("avg").unwrap().as_f64(), Some(21.25));
        assert_eq!(cpu.get("min").unwrap().as_f64(), Some(12.5));
        assert_eq!(cpu.get("peak").unwrap().as_f64(), Some(30.0));
        assert_eq!(cpu.get("last").unwrap().as_f64(), Some(30.0));
        let processes = parsed.get("processes").unwrap().as_array().unwrap();
        assert_eq!(processes.len(), 1);
        assert_eq!(processes[0].get("pid").unwrap().as_u32(), Some(4242));
    }
}
