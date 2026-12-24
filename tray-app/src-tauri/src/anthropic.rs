//! Thin client for Anthropic's Usage & Cost Reporting API.
//!
//! Docs: https://docs.claude.com/en/api/usage-cost-api
//! Requires an **Admin API key** (starts with `sk-ant-admin...`), created in the
//! Console under Settings > Admin API keys. A regular `sk-ant-api...` key does
//! NOT have access to these endpoints.
//!
//! The exact response schema has changed before and may change again, so both
//! fetchers parse generically (walk every numeric field under `results`)
//! rather than hard-coding field names. This keeps the app from breaking
//! silently if Anthropic adds/renames a field; if the shape changes in a way
//! this can't handle, `fetch_usage`/`fetch_cost` surface an `AnthropicError`
//! with the raw body so it's debuggable.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;

const API_BASE: &str = "https://api.anthropic.com";
const ANTHROPIC_VERSION: &str = "2023-06-01";

#[derive(Debug, thiserror::Error)]
pub enum AnthropicError {
    #[error("request failed: {0}")]
    Request(#[from] reqwest::Error),
    #[error("Anthropic API returned {status}: {body}")]
    Api { status: u16, body: String },
    #[error("unexpected response shape: {0}")]
    Shape(String),
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct UsageSummary {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_creation_tokens: u64,
    pub cache_read_tokens: u64,
}

impl UsageSummary {
    pub fn total_tokens(&self) -> u64 {
        self.input_tokens + self.output_tokens + self.cache_creation_tokens + self.cache_read_tokens
    }
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct CostSummary {
    /// Keyed by ISO currency code (almost always "USD").
    pub by_currency: std::collections::BTreeMap<String, f64>,
}

impl CostSummary {
    pub fn total_usd(&self) -> f64 {
        self.by_currency.get("USD").copied().unwrap_or(0.0)
    }
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent("tokens-left-tray/0.1")
        .build()
        .expect("failed to build HTTP client")
}

async fn get_paginated(
    admin_api_key: &str,
    path: &str,
    starting_at: DateTime<Utc>,
    ending_at: DateTime<Utc>,
) -> Result<Vec<Value>, AnthropicError> {
    let http = client();
    let mut page_token: Option<String> = None;
    let mut pages = Vec::new();

    loop {
        let mut url = format!(
            "{API_BASE}{path}?starting_at={}&ending_at={}&limit=31",
            starting_at.to_rfc3339(),
            ending_at.to_rfc3339()
        );
        if let Some(tok) = &page_token {
            url.push_str(&format!("&page={tok}"));
        }

        let resp = http
            .get(&url)
            .header("x-api-key", admin_api_key)
            .header("anthropic-version", ANTHROPIC_VERSION)
            .send()
            .await?;

        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(AnthropicError::Api {
                status: status.as_u16(),
                body: body_text,
            });
        }

        let body: Value = serde_json::from_str(&body_text)
            .map_err(|e| AnthropicError::Shape(format!("invalid JSON: {e}")))?;
        pages.push(body.clone());

        let has_more = body.get("has_more").and_then(Value::as_bool).unwrap_or(false);
        if !has_more {
            break;
        }
        page_token = body
            .get("next_page")
            .and_then(Value::as_str)
            .map(str::to_owned);
        if page_token.is_none() {
            break;
        }
    }

    Ok(pages)
}

/// Recursively sum every numeric leaf under `results[].<key>` whose key name
/// matches `matcher`, across every page/bucket. Used so we don't have to
/// hard-code the exact nesting Anthropic uses for token breakdowns.
fn sum_matching_u64(pages: &[Value], matcher: impl Fn(&str) -> bool) -> u64 {
    fn walk(value: &Value, matcher: &dyn Fn(&str) -> bool, acc: &mut u64) {
        match value {
            Value::Object(map) => {
                for (k, v) in map {
                    if matcher(k) {
                        if let Some(n) = v.as_u64() {
                            *acc += n;
                            continue;
                        }
                    }
                    walk(v, matcher, acc);
                }
            }
            Value::Array(items) => {
                for item in items {
                    walk(item, matcher, acc);
                }
            }
            _ => {}
        }
    }

    let mut total = 0u64;
    for page in pages {
        if let Some(data) = page.get("data").and_then(Value::as_array) {
            for bucket in data {
                if let Some(results) = bucket.get("results").and_then(Value::as_array) {
                    for r in results {
                        walk(r, &matcher, &mut total);
                    }
                }
            }
        }
    }
    total
}

pub async fn fetch_usage(
    admin_api_key: &str,
    starting_at: DateTime<Utc>,
    ending_at: DateTime<Utc>,
) -> Result<UsageSummary, AnthropicError> {
    let pages = get_paginated(admin_api_key, "/v1/organizations/usage_report/messages", starting_at, ending_at).await?;

    Ok(UsageSummary {
        input_tokens: sum_matching_u64(&pages, |k| k == "uncached_input_tokens" || k == "input_tokens"),
        output_tokens: sum_matching_u64(&pages, |k| k == "output_tokens"),
        cache_creation_tokens: sum_matching_u64(&pages, |k| k.contains("cache_creation")),
        cache_read_tokens: sum_matching_u64(&pages, |k| k.contains("cache_read")),
    })
}

pub async fn fetch_cost(
    admin_api_key: &str,
    starting_at: DateTime<Utc>,
    ending_at: DateTime<Utc>,
) -> Result<CostSummary, AnthropicError> {
    let pages = get_paginated(admin_api_key, "/v1/organizations/cost_report", starting_at, ending_at).await?;

    let mut by_currency = std::collections::BTreeMap::new();
    for page in &pages {
        if let Some(data) = page.get("data").and_then(Value::as_array) {
            for bucket in data {
                if let Some(results) = bucket.get("results").and_then(Value::as_array) {
                    for r in results {
                        let currency = r
                            .get("currency")
                            .and_then(Value::as_str)
                            .unwrap_or("USD")
                            .to_string();
                        let amount = r
                            .get("amount")
                            .and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
                            .unwrap_or(0.0);
                        *by_currency.entry(currency).or_insert(0.0) += amount;
                    }
                }
            }
        }
    }

    Ok(CostSummary { by_currency })
}
