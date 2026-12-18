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

const SID: &str = "ses_01a28846-d038-7e7e-991e-03824ef1bf1e";

#[tokio::test]
async fn smart_router_session_lifecycle_hits_each_v2_route() {
    let server = MockServer::start().await;
    let tools = json!({"tools": [{"name": "gmail_send", "description": "Send an email"}]});
    let session = json!({"session_id": SID, "tools": 1, "usage": {"cost_usd": 0.00002}});
    let task = json!({"task": "email bob that the deck is ready"});
    let decision = json!({
        "decision": "call",
        "tool": "gmail_send",
        "args": {"to": "bob@example.com"},
        "route_id": "rt_1",
        "usage": {"cost_usd": 0.0002}
    });
    Mock::given(method("POST"))
        .and(path("/router/v2/sessions"))
        .and(header("x-api-key", "key_1"))
        .and(body_json(tools.clone()))
        .respond_with(ResponseTemplate::new(201).set_body_json(session.clone()))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/router/v2/sessions/{SID}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"session_id": SID})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/router/v2/sessions/{SID}/tools")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"tools": []})))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(format!("/router/v2/sessions/{SID}/tools")))
        .and(body_json(tools.clone()))
        .respond_with(ResponseTemplate::new(200).set_body_json(session.clone()))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(format!("/router/v2/sessions/{SID}/route")))
        .and(body_json(task.clone()))
        .respond_with(ResponseTemplate::new(200).set_body_json(decision.clone()))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path(format!("/router/v2/sessions/{SID}")))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;

    let client = TinyHumansClient::new(server.uri()).with_api_key(Some("key_1".into()));
    let router = client.router();
    assert_eq!(*router.create_session(&tools).await.unwrap(), session);
    assert_eq!(router.get_session(SID).await.unwrap()["session_id"], SID);
    assert_eq!(
        *router.session_tools(SID).await.unwrap(),
        json!({"tools": []})
    );
    assert_eq!(*router.add_tools(SID, &tools).await.unwrap(), session);
    assert_eq!(*router.route_session(SID, &task).await.unwrap(), decision);
    router.delete_session(SID).await.unwrap();
}

#[tokio::test]
async fn smart_router_expired_session_is_a_status_error_with_the_router_error() {
    let server = MockServer::start().await;
    let refusal = json!({"error": {"code": "not_found", "message": "session not found"}});
    Mock::given(method("POST"))
        .and(path(format!("/router/v2/sessions/{SID}/route")))
        .respond_with(ResponseTemplate::new(404).set_body_json(refusal.clone()))
        .mount(&server)
        .await;

    let client = TinyHumansClient::new(server.uri());
    let err = client
        .router()
        .route_session(SID, &json!({"task": "t"}))
        .await
        .unwrap_err();
    match err {
        Error::Status { status, body } => {
            assert_eq!(status, 404);
            assert_eq!(body, refusal);
        }
        other => panic!("expected a status error, got {other:?}"),
    }
}

#[tokio::test]
async fn smart_router_session_ids_are_one_encoded_path_segment() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/router/v2/sessions/a%2F..%2Fb"))
        .respond_with(
            ResponseTemplate::new(404).set_body_json(json!({"error": {"code": "not_found"}})),
        )
        .mount(&server)
        .await;

    let client = TinyHumansClient::new(server.uri());
    let err = client.router().get_session("a/../b").await.unwrap_err();
    assert!(matches!(err, Error::Status { status: 404, .. }));
}
