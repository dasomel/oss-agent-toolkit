//! Source dates, freshness, and per-source metadata.

use crate::contract::Source;
use jiff::{Unit, ZonedDateTime, civil::Date};
use serde_json::{Value, json};

const FRESHNESS_DAYS: i64 = 180;

/// Exactly `YYYY-MM-DD`; `strptime` alone would also take `2026-1-5` or leading spaces.
pub(crate) fn parse_date(text: &str) -> Option<Date> {
    let shaped = text.len() == 10
        && text.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            _ => b.is_ascii_digit(),
        });
    shaped
        .then(|| Date::strptime("%Y-%m-%d", text).ok())
        .flatten()
}

fn freshness_on(updated_at: Option<&str>, today: Date) -> Value {
    let age = updated_at
        .and_then(parse_date)
        .and_then(|date| date.until((Unit::Day, today)).ok())
        .map(|span| i64::from(span.get_days()));
    let status = match age {
        Some(days) if days < 0 => "future-dated",
        Some(days) if days > FRESHNESS_DAYS => "stale",
        Some(_) => "current",
        None => "unknown",
    };
    json!({"status": status, "updated_at": updated_at, "age_days": age, "max_age_days": FRESHNESS_DAYS})
}

pub(crate) fn freshness(updated_at: Option<&str>) -> Value {
    freshness_on(updated_at, ZonedDateTime::now().date())
}

pub(crate) fn metadata(source: Source, data: &Value, checkout: &Value) -> Value {
    let updated_at = data["updated_at"].as_str();
    json!({"file": source.file(), "version": data["version"], "updated_at": data["updated_at"],
        "freshness": freshness(updated_at), "checkout": checkout})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freshness_turns_stale_after_180_days() {
        let today = Date::strptime("%Y-%m-%d", "2026-07-01").unwrap();
        let cases = [
            (Some("2026-07-02"), "future-dated", Some(-1)),
            (Some("2026-07-01"), "current", Some(0)),
            (Some("2026-01-02"), "current", Some(180)),
            (Some("2026-01-01"), "stale", Some(181)),
            (Some("2026-1-1"), "unknown", None),
            (None, "unknown", None),
        ];
        for (updated_at, status, age) in cases {
            let result = freshness_on(updated_at, today);
            assert_eq!(result["status"], status, "{updated_at:?}");
            assert_eq!(result["age_days"], json!(age), "{updated_at:?}");
        }
    }
}
