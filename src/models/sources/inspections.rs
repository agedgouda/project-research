//! Food inspections published by Montgomery County, Maryland as open data
//! (<https://data.montgomerycountymd.gov/d/dkrp-gr48>).
//!
//! Each topic lists the businesses it reads. Only inspections that found a
//! problem are summarised. The owner's name is never asked for.

use std::time::Duration;

use chrono::NaiveDateTime;
use loco_rs::prelude::*;
use serde_json::Value;

use super::{ItemKind, Page, SourceItem};
use crate::models::settings::PlainSettings;

pub const SOURCE: &str = "inspections";
/// Every inspection is filed under the county.
pub const COMMUNITY: &str = "Montgomery County, MD";
const API: &str = "https://data.montgomerycountymd.gov/resource/dkrp-gr48.json";
/// Most inspections read per business.
const LIMIT: &str = "100";

const ABOUT: &[&str] = &[
    "registration_number",
    "inspection_number",
    "business_name",
    "address",
    "city",
    "inspection_type",
    "inspection_start_date",
    "status",
];

/// What each inspection checks: the data's column and a readable name.
const CHECKS: &[(&str, &str)] = &[
    ("food_from_approved_source", "food from an approved source"),
    (
        "food_protected_from_contamination",
        "food protected from contamination",
    ),
    ("workers_restricted", "ill workers restricted"),
    ("proper_hand_washing", "proper hand washing"),
    (
        "cooling_time_and_temperature",
        "cooling time and temperature",
    ),
    ("cold_holding_temperature", "cold holding temperature"),
    ("hot_holding_temperature", "hot holding temperature"),
    (
        "cooking_time_and_temperature",
        "cooking time and temperature",
    ),
    (
        "reheating_time_and_temperature",
        "reheating time and temperature",
    ),
    (
        "hot_and_cold_running_water_provided",
        "hot and cold running water",
    ),
    ("proper_sewage_disposal", "proper sewage disposal"),
    (
        "toxic_substances_and_pesticides",
        "toxic substances and pesticides",
    ),
    ("rodents_and_insects", "rodents and insects"),
    ("nutritional_labeling", "nutritional labeling"),
    ("trans_fat_ban", "trans fat ban"),
    ("nosmoking_sign_posted", "no-smoking sign posted"),
];

/// A business whose inspections are read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub name: String,
    pub address: String,
}

impl Place {
    /// Reads `business name | street address`.
    #[must_use]
    pub fn parse(line: &str) -> Option<Self> {
        let (name, address) = line.split_once('|')?;
        let (name, address) = (name.trim(), address.trim());
        (!name.is_empty() && !address.is_empty()).then(|| Self {
            name: name.to_string(),
            address: address.to_string(),
        })
    }

    /// The query's condition. A quote in a value is doubled, as SQL does.
    fn condition(&self) -> String {
        let quoted = |s: &str| s.to_uppercase().replace('\'', "''");
        format!(
            "upper(business_name) like '{}%' AND upper(address) like '{}%'",
            quoted(&self.name),
            quoted(&self.address)
        )
    }
}

pub struct InspectionsClient {
    http: reqwest::Client,
}

impl InspectionsClient {
    /// # Errors
    /// When the HTTP client cannot be built.
    pub fn new(settings: &PlainSettings) -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(settings.user_agent.clone())
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|e| Error::Message(format!("could not build HTTP client: {e}")))?;
        Ok(Self { http })
    }

    /// The business's latest inspections, newest first.
    ///
    /// # Errors
    /// On network or API failures.
    pub async fn page(&self, place: &Place) -> Result<Page> {
        let columns = ABOUT
            .iter()
            .copied()
            .chain(CHECKS.iter().map(|(column, _)| *column))
            .collect::<Vec<_>>()
            .join(",");
        let condition = place.condition();
        // The data repeats each row many times; grouping by every column
        // returns each distinct row once.
        let query = [
            ("$select", columns.as_str()),
            ("$where", condition.as_str()),
            ("$group", columns.as_str()),
            ("$order", "inspection_start_date DESC"),
            ("$limit", LIMIT),
        ];
        let res = self
            .http
            .get(API)
            .query(&query)
            .send()
            .await
            .map_err(|e| Error::Message(format!("food inspections failed: {e}")))?;
        let status = res.status();
        if !status.is_success() {
            return Err(Error::Message(format!(
                "food inspections returned {status}"
            )));
        }
        let body: Value = res
            .json()
            .await
            .map_err(|e| Error::Message(format!("food inspections were not JSON: {e}")))?;
        Ok(parse(&body))
    }
}

/// The inspections in a reply, newest first, one item each.
#[must_use]
pub fn parse(body: &Value) -> Page {
    let mut items: Vec<SourceItem> = Vec::new();
    for item in body.as_array().into_iter().flatten().filter_map(parse_row) {
        // Rows of one inspection that differ are merged.
        match items.iter_mut().find(|i| i.id == item.id) {
            Some(seen) if seen.body != item.body && !item.noise => {
                if seen.noise {
                    *seen = item;
                } else {
                    seen.body = format!("{}\n{}", seen.body, item.body);
                }
            }
            Some(_) => {}
            None => items.push(item),
        }
    }
    Page { items, next: None }
}

fn parse_row(row: &Value) -> Option<SourceItem> {
    let get = |key: &str| row.get(key).and_then(Value::as_str).unwrap_or("").trim();
    let date = get("inspection_start_date");
    let posted_at = NaiveDateTime::parse_from_str(date, "%Y-%m-%dT%H:%M:%S%.f")
        .ok()?
        .and_utc();
    let problems: Vec<String> = CHECKS
        .iter()
        .filter(|(column, _)| is_problem(get(column)))
        .map(|(column, name)| format!("{name}: {}", get(column)))
        .collect();
    let status = get("status");
    let shut = status == "Fail" || status.starts_with("Closed");
    let found = if problems.is_empty() {
        "none listed".to_string()
    } else {
        problems.join("; ")
    };
    Some(SourceItem {
        source: SOURCE,
        id: format!(
            "moco_{}_{}_{date}",
            get("registration_number"),
            get("inspection_number")
        ),
        kind: ItemKind::Post,
        community: COMMUNITY.to_string(),
        title: Some(format!(
            "County food inspection of {}, {}, {}",
            get("business_name"),
            get("address"),
            get("city")
        )),
        body: format!(
            "Inspection type: {}. Result: {status}. Violations found: {found}.",
            get("inspection_type")
        ),
        posted_at,
        noise: status == "Cancelled" || (problems.is_empty() && !shut),
    })
}

/// "Not In Compliance", "Corrected Onsite" and their repeat violations.
fn is_problem(value: &str) -> bool {
    value.starts_with("Not In Compliance") || value.starts_with("Corrected Onsite")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(number: &str, status: &str, cold: &str) -> Value {
        json!({
            "registration_number": "1", "inspection_number": number,
            "business_name": "SILVER DINER", "owner": "Jane Doe",
            "address": "12276 ROCKVILLE PIKE", "city": "ROCKVILLE",
            "inspection_type": "Annual", "status": status,
            "inspection_start_date": "2026-09-29T00:00:00.000",
            "proper_hand_washing": "Not Observed",
            "cold_holding_temperature": cold
        })
    }

    #[test]
    fn keeps_only_inspections_with_problems() {
        let body = json!([
            row("a", "Pass", "Not In Compliance"),
            row("a", "Pass", "Not In Compliance"),
            row("b", "Pass", "In Compliance"),
            row("c", "Fail", "In Compliance"),
            row("d", "Pass", "Corrected Onsite Repeat Violation"),
            row("e", "Cancelled", "Not In Compliance"),
            {"inspection_number": "no date"}
        ]);
        let items = parse(&body).items;
        let kept: Vec<(&str, bool)> = items.iter().map(|i| (i.id.as_str(), !i.noise)).collect();
        let date = "2026-09-29T00:00:00.000";
        let ids = ["a", "b", "c", "d", "e"].map(|n| format!("moco_1_{n}_{date}"));
        let expected = [true, false, true, true, false];
        assert_eq!(
            kept,
            ids.iter()
                .map(String::as_str)
                .zip(expected)
                .collect::<Vec<_>>()
        );
        let text = items[0].searchable_text();
        assert!(text.contains("SILVER DINER, 12276 ROCKVILLE PIKE, ROCKVILLE"));
        assert!(text.contains("Violations found: cold holding temperature: Not In Compliance."));
        assert!(
            !text.contains("hand washing"),
            "not observed is not a problem"
        );
        assert!(!text.contains("Jane"), "the owner is never included");
    }

    #[test]
    fn reads_places_and_escapes_them() {
        assert_eq!(Place::parse("Silver Diner"), None);
        assert_eq!(Place::parse(" | 1 Main St"), None);
        let place = Place::parse(" Joe's Diner | 1 Main St ").unwrap();
        assert_eq!(
            place.condition(),
            "upper(business_name) like 'JOE''S DINER%' AND upper(address) like '1 MAIN ST%'"
        );
    }
}
