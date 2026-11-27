//! `ApiKey`: an extractor that admits a request only when it carries
//! `Authorization: Bearer <settings.access.api_key>`. Put it in a handler's
//! signature and the handler cannot run without a valid key.

use axum::{extract::FromRequestParts, http::request::Parts};
use loco_rs::prelude::*;

use crate::models::settings::{secret_matches, Settings};

pub struct ApiKey;

/// Whether an `Authorization` header value carries `expected` as a bearer
/// token. An empty `expected` never matches.
#[must_use]
pub fn bearer_matches(header: Option<&str>, expected: &str) -> bool {
    let Some(value) = header else {
        return false;
    };
    let mut parts = value.trim().splitn(2, ' ');
    let (Some(scheme), Some(token)) = (parts.next(), parts.next()) else {
        return false;
    };
    scheme.eq_ignore_ascii_case("bearer") && secret_matches(token.trim(), expected)
}

impl FromRequestParts<AppContext> for ApiKey {
    type Rejection = Error;

    async fn from_request_parts(
        parts: &mut Parts,
        ctx: &AppContext,
    ) -> Result<Self, Self::Rejection> {
        let expected = Settings::from_context(ctx)?.access.api_key;
        let header = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok());
        if bearer_matches(header, &expected) {
            Ok(Self)
        } else {
            Err(Error::Unauthorized(
                "missing or invalid API key".to_string(),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::bearer_matches;

    fn key() -> String {
        loco_rs::hash::random_string(32)
    }

    #[test]
    fn accepts_matching_bearer_token() {
        let k = key();
        assert!(bearer_matches(Some(&format!("Bearer {k}")), &k));
        assert!(bearer_matches(Some(&format!("bearer {k}")), &k));
    }

    #[test]
    fn rejects_missing_header() {
        assert!(!bearer_matches(None, &key()));
    }

    #[test]
    fn rejects_wrong_key() {
        let k = key();
        assert!(!bearer_matches(Some(&format!("Bearer {}", key())), &k));
        assert!(!bearer_matches(Some(&format!("Bearer {k}x")), &k));
    }

    #[test]
    fn rejects_other_schemes_and_bare_keys() {
        let k = key();
        assert!(!bearer_matches(Some(&format!("Basic {k}")), &k));
        assert!(!bearer_matches(Some(&k), &k));
        assert!(!bearer_matches(Some("Bearer"), &k));
    }

    #[test]
    fn rejects_everything_when_no_key_is_configured() {
        assert!(!bearer_matches(Some("Bearer "), ""));
        assert!(!bearer_matches(Some("Bearer anything"), ""));
    }
}
