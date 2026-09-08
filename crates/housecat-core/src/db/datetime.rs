//! Timestamp storage format for the SQLite layer.
//!
//! Timestamps are stored as RFC 3339 strings. Databases written by earlier
//! versions (and rows created by SQLite's own `datetime('now')`) use
//! `YYYY-MM-DD HH:MM:SS` instead, so reads accept both.

use chrono::{DateTime, NaiveDateTime, Utc};

/// Render a timestamp in the stored format.
pub fn format_datetime(value: DateTime<Utc>) -> String {
    value.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// Parse a stored timestamp, falling back to the current time for values that
/// no known format can read, so a malformed row never takes the app down.
pub fn parse_datetime(value: &str) -> DateTime<Utc> {
    parse_datetime_opt(Some(value)).unwrap_or_else(Utc::now)
}

/// Parse an optional stored timestamp, yielding `None` for absent or
/// unparseable values.
pub fn parse_datetime_opt(value: Option<&str>) -> Option<DateTime<Utc>> {
    let raw = value?.trim();
    if raw.is_empty() {
        return None;
    }

    if let Ok(parsed) = DateTime::parse_from_rfc3339(raw) {
        return Some(parsed.with_timezone(&Utc));
    }

    const NAIVE_FORMATS: &[&str] = &[
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M",
        "%Y-%m-%d",
    ];

    for format in NAIVE_FORMATS {
        if let Ok(parsed) = NaiveDateTime::parse_from_str(raw, format) {
            return Some(parsed.and_utc());
        }
        if let Ok(parsed) = chrono::NaiveDate::parse_from_str(raw, format) {
            return Some(parsed.and_hms_opt(0, 0, 0)?.and_utc());
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_rfc3339() {
        let parsed = parse_datetime("2026-01-02T03:04:05Z");
        assert_eq!(parsed.to_rfc3339(), "2026-01-02T03:04:05+00:00");
    }

    #[test]
    fn reads_sqlite_datetime_now_format() {
        let parsed = parse_datetime("2026-01-02 03:04:05");
        assert_eq!(parsed.to_rfc3339(), "2026-01-02T03:04:05+00:00");
    }

    #[test]
    fn reads_offset_timestamps_as_utc() {
        let parsed = parse_datetime("2026-01-02T12:04:05+09:00");
        assert_eq!(parsed.to_rfc3339(), "2026-01-02T03:04:05+00:00");
    }

    #[test]
    fn round_trips_now() {
        let now = Utc::now();
        let parsed = parse_datetime(&format_datetime(now));
        assert_eq!(parsed.timestamp(), now.timestamp());
    }

    #[test]
    fn optional_values() {
        assert!(parse_datetime_opt(None).is_none());
        assert!(parse_datetime_opt(Some("")).is_none());
        assert!(parse_datetime_opt(Some("not a date")).is_none());
        assert!(parse_datetime_opt(Some("2026-01-02")).is_some());
    }
}
