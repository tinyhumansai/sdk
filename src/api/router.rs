//! Tool routing: send one task with the caller's own tools, get back one tool
//! call with its arguments, or a handoff to the caller's agent.
//!
//! Needs an API key with the `router` scope. The answer is the router's own
//! body (`{decision, tool, args, reason, ...}`), not a `{success,data}`
//! envelope. A refusal is [`Error::Status`] carrying the router's `{detail}`;
//! a 429 means busy, so retry after a second.

use reqwest::Method;
use serde_json::Value;

use super::types::DynamicResponse;
use crate::{Error, HttpClient};

/// Typed client for the `/router/*` routes.
pub struct RouterApi<'a> {
    http: &'a HttpClient,
}

impl<'a> RouterApi<'a> {
    /// Create a new router API client.
    pub fn new(http: &'a HttpClient) -> Self {
        Self { http }
    }

    /// Route one task (`{task, tools, ...}`) to one of its tools, or back to
    /// the caller's agent. Billed per delivered route.
    pub async fn route(&self, body: &Value) -> Result<DynamicResponse, Error> {
        self.http
            .send_typed(Method::POST, "/router/v1/route", &[], Some(body), true)
            .await
    }
}
