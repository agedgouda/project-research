//! The cheap pre-filter that runs before anything is sent to the classifier.
//!
//! Entries come from `settings.keywords`. A plain entry is a phrase matched
//! case-insensitively, ignoring punctuation and runs of whitespace, so
//! "too complicated" matches "Too   complicated!". An entry starting with
//! `re:` is a case-insensitive regular expression, for patterns such as
//! `re:switch(ing|ed)? (away )?from (asana|monday|clickup|jira|trello)`.

use regex::{Regex, RegexBuilder};

/// The plain phrases among `entries`, as typed, for sources that can only
/// be searched by text. `re:` patterns cannot be searched for and are left out.
#[must_use]
pub fn search_terms(entries: &[String]) -> Vec<String> {
    let mut terms: Vec<String> = Vec::new();
    for entry in entries {
        let term = entry.trim();
        if term.is_empty() || term.starts_with("re:") {
            continue;
        }
        if !terms.iter().any(|t| t.eq_ignore_ascii_case(term)) {
            terms.push(term.to_string());
        }
    }
    terms
}

#[derive(Debug, Clone)]
pub struct KeywordFilter {
    phrases: Vec<String>,
    patterns: Vec<Regex>,
}

impl KeywordFilter {
    /// # Errors
    /// When a `re:` entry is not a valid regular expression.
    pub fn new(entries: &[String]) -> Result<Self, regex::Error> {
        let mut phrases = Vec::new();
        let mut patterns = Vec::new();
        for entry in entries {
            if let Some(pattern) = entry.strip_prefix("re:") {
                patterns.push(
                    RegexBuilder::new(pattern.trim())
                        .case_insensitive(true)
                        .build()?,
                );
            } else {
                let phrase = normalize(entry);
                if !phrase.is_empty() {
                    phrases.push(phrase);
                }
            }
        }
        Ok(Self { phrases, patterns })
    }

    /// The first keyword that matches `text`, if any.
    #[must_use]
    pub fn first_match(&self, text: &str) -> Option<String> {
        let normalized = normalize(text);
        // Pad so a phrase only matches on word boundaries.
        let padded = format!(" {normalized} ");
        if let Some(phrase) = self
            .phrases
            .iter()
            .find(|p| padded.contains(&format!(" {p} ")))
        {
            return Some(phrase.clone());
        }
        self.patterns
            .iter()
            .find(|re| re.is_match(&normalized) || re.is_match(text))
            .map(|re| format!("re:{}", re.as_str()))
    }

    #[must_use]
    pub fn matches(&self, text: &str) -> bool {
        self.first_match(text).is_some()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.phrases.is_empty() && self.patterns.is_empty()
    }
}

/// Lowercase, turn curly apostrophes straight, drop other punctuation except
/// apostrophes and slashes, and collapse whitespace.
fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last_space = true;
    for ch in text.chars() {
        let ch = match ch {
            '\u{2018}' | '\u{2019}' | '\u{02BC}' => '\'',
            c => c,
        };
        if ch.is_alphanumeric() || ch == '\'' || ch == '/' {
            out.extend(ch.to_lowercase());
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::{search_terms, KeywordFilter};

    #[test]
    fn search_terms_are_the_plain_phrases() {
        let entries = [
            "too complicated",
            "re:asana",
            " Too Complicated ",
            "learning curve",
            "",
        ]
        .map(String::from);
        assert_eq!(
            search_terms(&entries),
            vec!["too complicated", "learning curve"]
        );
    }

    fn filter(entries: &[&str]) -> KeywordFilter {
        let entries: Vec<String> = entries.iter().map(ToString::to_string).collect();
        KeywordFilter::new(&entries).expect("valid keywords")
    }

    #[test]
    fn matches_phrase_case_insensitively() {
        let f = filter(&["too complicated"]);
        assert!(f.matches("Honestly Asana is TOO COMPLICATED for us"));
    }

    #[test]
    fn ignores_punctuation_and_extra_whitespace() {
        let f = filter(&["too many features"]);
        assert!(f.matches("It has too   many\nfeatures!!"));
        assert!(f.matches("too-many-features"));
    }

    #[test]
    fn normalizes_curly_apostrophes() {
        let f = filter(&["don't have a tool"]);
        assert!(f.matches("We don\u{2019}t have a tool yet"));
    }

    #[test]
    fn requires_word_boundaries() {
        let f = filter(&["overwhelming"]);
        assert!(!f.matches("the overwhelmingness of it"));
        assert!(f.matches("ClickUp is overwhelming."));
    }

    #[test]
    fn does_not_match_unrelated_text() {
        let f = filter(&["steep learning curve", "need a project management tool"]);
        assert!(!f.matches("What CRM do you use for a small bakery?"));
    }

    #[test]
    fn supports_regex_entries() {
        let f = filter(&["re:switch(ing|ed)? (away )?from (asana|monday|clickup|jira|trello)"]);
        assert!(f.matches("We're switching away from Monday next month"));
        assert!(f.matches("Switched from ClickUp, AMA"));
        assert!(!f.matches("switching from email to slack"));
    }

    #[test]
    fn reports_which_keyword_matched() {
        let f = filter(&["looking for a simple", "overwhelming"]);
        assert_eq!(
            f.first_match("Looking for a simple PM tool").as_deref(),
            Some("looking for a simple")
        );
    }

    #[test]
    fn rejects_invalid_regex() {
        let entries = vec!["re:(unclosed".to_string()];
        assert!(KeywordFilter::new(&entries).is_err());
    }

    #[test]
    fn empty_filter_matches_nothing() {
        let f = filter(&[]);
        assert!(f.is_empty());
        assert!(!f.matches("too complicated"));
    }
}
