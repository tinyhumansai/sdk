use serde_json::json;
use tinyhumans_sdk::{Error, TinyHumansClient};
use wiremock::matchers::{body_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn route_posts_body_and_returns_the_answer_as_sent() {
    let server = MockServer::start().await;
    let body = json!({
        "task": "email the notes to the team",
        "tools": [{
            "name": "send_email",
            "description": "Send an email",
            "parameters": {"type": "object", "properties": {"to": {"type": "string"}}}
        }]
    });
    // The router answers with its own body, not a `{success,data}` envelope.
    let answer = json!({
        "decision": "tool",
        "tool": "send_email",
        "args": {"to": "team@example.com"},
        "reason": "matched"
    });
    Mock::given(method("POST"))
        .and(path("/router/v1/route"))
        .and(header("x-api-key", "key_1"))
        .and(body_json(body.clone()))
        .respond_with(ResponseTemplate::new(200).set_body_json(answer.clone()))
        .mount(&server)
        .await;

    let client = TinyHumansClient::new(server.uri()).with_api_key(Some("key_1".into()));
    let result = client.router().route(&body).await.unwrap();
    assert_eq!(*result, answer);
}

#[tokio::test]
async fn route_busy_is_a_status_error_with_the_router_detail() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/router/v1/route"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("Retry-After", "1")
                .set_body_json(json!({"detail": "busy, retry shortly"})),
        )
        .mount(&server)
        .await;

    let client = TinyHumansClient::new(server.uri());
    let err = client
        .router()
        .route(&json!({"task": "t", "tools": []}))
        .await
        .unwrap_err();
    match err {
        Error::Status { status, body } => {
            assert_eq!(status, 429);
            assert_eq!(body, json!({"detail": "busy, retry shortly"}));
        }
        other => panic!("expected a status error, got {other:?}"),
    }
}
