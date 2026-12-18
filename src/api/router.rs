//! Tool routing: send one task with the caller's own tools, get back one tool
//! call with its arguments, or a handoff to the caller's agent.
//!
//! Needs an API key with the `router` scope. The answer is the router's own
//! body (`{decision, tool, args, reason, ...}`), not a `{success,data}`
//! envelope. A refusal is [`Error::Status`] carrying the router's `{detail}`;
//! a 429 means busy, so retry after a second.
//!
//! The smart router (`/router/v2`) keeps a session of the caller's tools, so a
//! task sends only itself: [`RouterApi::create_session`] once, then
//! [`RouterApi::route_session`] per task. Its answers are `{decision: call |
//! agent | clarify, tool, args, ..., usage}`, where `usage.cost_usd` is what the
//! call was charged; its refusals are [`Error::Status`] with `{error: {code,
//! message}}`. A session expires (404 `not_found`); create a new one then.

use reqwest::Method;
use serde_json::Value;

use super::types::DynamicResponse;
use crate::{enc, Error, HttpClient};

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

    /// Create a smart-router session from `{tools, metadata?, ttl_seconds?}`.
    /// Billed at the cost of embedding tools not seen before.
    pub async fn create_session(&self, body: &Value) -> Result<DynamicResponse, Error> {
        self.http
            .send_typed(Method::POST, "/router/v2/sessions", &[], Some(body), false)
            .await
    }

    /// Describe a session: tool names, counts, metadata and expiry. Free.
    pub async fn get_session(&self, session_id: &str) -> Result<DynamicResponse, Error> {
        let path = format!("/router/v2/sessions/{}", enc(session_id));
        self.http
            .send_typed(Method::GET, &path, &[], None, false)
            .await
    }

    /// Delete a session. Free.
    pub async fn delete_session(&self, session_id: &str) -> Result<(), Error> {
        let path = format!("/router/v2/sessions/{}", enc(session_id));
        self.http
            .send(Method::DELETE, &path, &[], None, false)
            .await
            .map(|_| ())
    }

    /// List a session's tools with their content hashes. Free.
    pub async fn session_tools(&self, session_id: &str) -> Result<DynamicResponse, Error> {
        let path = format!("/router/v2/sessions/{}/tools", enc(session_id));
        self.http
            .send_typed(Method::GET, &path, &[], None, false)
            .await
    }

    /// Add `{tools}` to a session, replacing any with the same name. Billed at
    /// the cost of embedding new tools.
    pub async fn add_tools(
        &self,
        session_id: &str,
        body: &Value,
    ) -> Result<DynamicResponse, Error> {
        let path = format!("/router/v2/sessions/{}/tools", enc(session_id));
        self.http
            .send_typed(Method::POST, &path, &[], Some(body), false)
            .await
    }

    /// Route one task (`{task, now?, scope?}`) against a session's tools.
    /// Billed at the models' cost, except a `degraded` answer.
    pub async fn route_session(
        &self,
        session_id: &str,
        body: &Value,
    ) -> Result<DynamicResponse, Error> {
        let path = format!("/router/v2/sessions/{}/route", enc(session_id));
        self.http
            .send_typed(Method::POST, &path, &[], Some(body), false)
            .await
    }
}
