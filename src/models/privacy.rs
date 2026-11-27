//! Keeps user-identifiable data out of the database and logs.
//!
//! - Reddit item ids are stored only as an HMAC-SHA256 hash keyed with
//!   `settings.privacy.id_hash_key`, which is enough to de-duplicate but
//!   cannot be turned back into a link to the post.
//! - Every string the app stores from a classification passes through
//!   [`scrub`], which removes emails, links, Reddit/@ handles and phone
//!   numbers.
//! - Post times are rounded down to the hour, so a stored time cannot be
//!   matched to one specific post.

use std::{fmt::Write as _, sync::OnceLock};

use chrono::{DateTime, DurationRound, TimeDelta, Utc};
use hmac::{Hmac, KeyInit, Mac};
use regex::Regex;
use sha2::Sha256;

const REMOVED: &str = "[removed]";

/// A stable, non-reversible id for a Reddit item.
#[must_use]
pub fn hash_item_id(key: &str, reddit_id: &str) -> String {
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(key.as_bytes()) else {
        unreachable!("HMAC accepts keys of any length")
    };
    mac.update(reddit_id.as_bytes());
    let bytes = mac.finalize().into_bytes();
    bytes.iter().fold(String::with_capacity(64), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// Rounds a timestamp down to the start of its hour.
#[must_use]
pub fn coarse_time(t: DateTime<Utc>) -> DateTime<Utc> {
    t.duration_trunc(TimeDelta::hours(1)).unwrap_or(t)
}

fn patterns() -> &'static [Regex] {
    static PATTERNS: OnceLock<Vec<Regex>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        [
            // email addresses
            r"(?i)\b[A-Z0-9._%+-]+@[A-Z0-9.-]+\.[A-Z]{2,}\b",
            // links
            r"(?i)\bhttps?://\S+",
            r"(?i)\bwww\.\S+",
            // Reddit user mentions: u/name, /u/name
            r"(?i)(?:^|[^A-Z0-9_])/?u/[A-Z0-9_-]{2,}",
            // @handles
            r"(?i)(?:^|[^A-Z0-9_.])@[A-Z0-9_.]{2,}",
            // phone numbers: 7+ digits with optional separators
            r"\+?\d[\d\s().-]{6,}\d",
        ]
        .iter()
        .map(|p| Regex::new(p).unwrap_or_else(|e| unreachable!("built-in pattern: {e}")))
        .collect()
    })
}

/// Removes emails, links, handles and phone numbers from `text`.
#[must_use]
pub fn scrub(text: &str) -> String {
    let mut out = text.to_string();
    for re in patterns() {
        out = re
            .replace_all(&out, |caps: &regex::Captures<'_>| {
                // Keep a leading separator the pattern consumed.
                let m = &caps[0];
                let lead: String = m
                    .chars()
                    .take_while(|c| !c.is_alphanumeric() && *c != '/' && *c != '@' && *c != '+')
                    .collect();
                format!("{lead}{REMOVED}")
            })
            .into_owned();
    }
    out
}

/// [`scrub`] for optional values; an all-removed value becomes `None`.
#[must_use]
pub fn scrub_opt(text: Option<&str>) -> Option<String> {
    text.map(scrub)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s != REMOVED)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn hashes_are_stable_keyed_and_opaque() {
        let key = loco_rs::hash::random_string(32);
        let other = loco_rs::hash::random_string(32);
        let a = hash_item_id(&key, "t3_abc123");
        assert_eq!(a, hash_item_id(&key, "t3_abc123"));
        assert_ne!(a, hash_item_id(&key, "t3_abc124"));
        assert_ne!(a, hash_item_id(&other, "t3_abc123"));
        assert_eq!(a.len(), 64);
        assert!(!a.contains("abc123"));
    }

    #[test]
    fn rounds_time_to_the_hour() {
        let t = Utc.with_ymd_and_hms(2026, 11, 27, 14, 37, 12).unwrap();
        assert_eq!(
            coarse_time(t),
            Utc.with_ymd_and_hms(2026, 11, 27, 14, 0, 0).unwrap()
        );
    }

    #[test]
    fn removes_contact_details_and_handles() {
        let s = scrub(
            "Ask u/jane_pm or /u/bob-smith, mail jane@acme.io, see https://acme.io/x \
             or www.acme.io, ping @janepm, call +1 (555) 123-4567.",
        );
        for leaked in [
            "jane_pm",
            "bob-smith",
            "jane@acme.io",
            "acme.io",
            "@janepm",
            "555",
        ] {
            assert!(!s.contains(leaked), "{leaked} leaked in: {s}");
        }
        assert!(
            s.starts_with("Ask [removed] or [removed], mail [removed]"),
            "{s}"
        );
    }

    #[test]
    fn leaves_ordinary_text_alone() {
        let text =
            "A 5 person agency finds ClickUp overwhelming; they want something simpler in 2026.";
        assert_eq!(scrub(text), text);
    }

    #[test]
    fn empty_after_scrub_becomes_none() {
        assert_eq!(scrub_opt(Some("u/someone")), None);
        assert_eq!(scrub_opt(Some(" Asana ")), Some("Asana".to_string()));
        assert_eq!(scrub_opt(None), None);
    }
}
