//! Phase-boundary acceptance tests for per-request attempt policies (GQAdonis/liter-llm#9).
//!
//! Each scenario ID from the adopted contract has a test named for it, and each
//! negative control is a separate `nc_` test. The real proxy
//! (`ProxyServer::new(config).into_router()`) is served on 127.0.0.1:0 and called
//! over HTTP. Upstream providers are request-counting synthetic servers; every
//! count is read from the upstream's own log, never from the proxy's receipt.

#[allow(dead_code)]
mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::Response;
use bytes::Bytes;
use liter_llm_proxy::ProxyServer;
use liter_llm_proxy::config::ProxyConfig;
use serde_json::{Value, json};
use tokio::task::JoinHandle;

const CHAT_OK: &str = r#"{"id":"chatcmpl-ap","object":"chat.completion","created":1700000000,"model":"gpt-4o","choices":[{"index":0,"message":{"role":"assistant","content":"ok"},"finish_reason":"stop"}],"usage":{"prompt_tokens":5,"completion_tokens":1,"total_tokens":6}}"#;
const CHUNK_1: &str = r#"{"id":"chatcmpl-ap","object":"chat.completion.chunk","created":1700000000,"model":"gpt-4o","choices":[{"index":0,"delta":{"role":"assistant","content":"Hi"},"finish_reason":null}]}"#;
const CHUNK_2: &str = r#"{"id":"chatcmpl-ap","object":"chat.completion.chunk","created":1700000000,"model":"gpt-4o","choices":[{"index":0,"delta":{},"finish_reason":"stop"}]}"#;
const EMBED_OK: &str = r#"{"object":"list","data":[{"object":"embedding","embedding":[0.1,0.2],"index":0}],"model":"text-embedding-3-small","usage":{"prompt_tokens":2,"total_tokens":2}}"#;
const OVERLOADED: &str = r#"{"error":{"message":"synthetic overload","type":"server_error"}}"#;

/// Distinctive strings the structured record must never contain.
const PROMPT: &str = "attempt-policy-private-prompt-7f3a";
const UPSTREAM_KEY: &str = "sk-upstream-attempt-policy-9c1e";

const MAX: &str = "x-liter-llm-max-attempts";
const FALLBACK: &str = "x-liter-llm-allow-fallback";
const ATTEMPTS: &str = "x-liter-llm-attempts";
const POLICY: &str = "x-liter-llm-attempt-policy";

// ── Synthetic upstream ─────────────────────────────────────────────────────

#[derive(Clone, Copy)]
enum Behaviour {
    /// Answer every request with this status and JSON body.
    Reply(u16, &'static str),
    /// Answer with a successful chat completion after this delay.
    Slow(Duration),
    /// Stream a complete chat completion.
    Stream,
    /// Open a stream, send one chunk, then break the connection without a final event.
    CutStream,
    /// Send one chunk, then end the response cleanly with no finish reason and no `[DONE]`.
    EndsEarly,
    /// Send a chunk carrying a finish reason, then end cleanly without `[DONE]`.
    FinishedWithoutDone,
    /// Answer the first request with a 503, then every later one with a successful
    /// chat completion after this delay.
    FailThenSlow(Duration),
}

#[derive(Clone, Debug)]
struct Received {
    header_names: Vec<String>,
    body: Value,
}

struct Upstream {
    url: String,
    received: Arc<Mutex<Vec<Received>>>,
    handle: JoinHandle<()>,
}

impl Upstream {
    async fn start(behaviour: Behaviour) -> Self {
        let received: Arc<Mutex<Vec<Received>>> = Arc::default();
        let log = Arc::clone(&received);
        let app = Router::new().fallback(move |req: Request| {
            let log = Arc::clone(&log);
            async move {
                let header_names = req.headers().keys().map(|name| name.as_str().to_owned()).collect();
                let bytes = axum::body::to_bytes(req.into_body(), usize::MAX)
                    .await
                    .unwrap_or_default();
                let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
                let index = {
                    let mut log = log.lock().expect("upstream log");
                    log.push(Received { header_names, body });
                    log.len() - 1
                };
                respond(behaviour, index).await
            }
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind upstream");
        let url = format!("http://{}", listener.local_addr().expect("upstream addr"));
        let handle = tokio::spawn(async move {
            axum::serve(listener, app).await.expect("upstream serve");
        });
        Self { url, received, handle }
    }

    fn count(&self) -> usize {
        self.received.lock().expect("upstream log").len()
    }

    fn received(&self) -> Vec<Received> {
        self.received.lock().expect("upstream log").clone()
    }
}

impl Drop for Upstream {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

async fn respond(behaviour: Behaviour, index: usize) -> Response {
    match behaviour {
        Behaviour::Reply(status, body) => json_response(status, body),
        Behaviour::FailThenSlow(_) if index == 0 => json_response(503, OVERLOADED),
        Behaviour::FailThenSlow(delay) => {
            tokio::time::sleep(delay).await;
            json_response(200, CHAT_OK)
        }
        Behaviour::Slow(delay) => {
            tokio::time::sleep(delay).await;
            json_response(200, CHAT_OK)
        }
        Behaviour::Stream => Response::builder()
            .status(200)
            .header("content-type", "text/event-stream")
            .body(Body::from(format!(
                "data: {CHUNK_1}\n\ndata: {CHUNK_2}\n\ndata: [DONE]\n\n"
            )))
            .expect("stream response"),
        Behaviour::EndsEarly => Response::builder()
            .status(200)
            .header("content-type", "text/event-stream")
            .body(Body::from(format!("data: {CHUNK_1}\n\n")))
            .expect("early-ending stream response"),
        Behaviour::FinishedWithoutDone => Response::builder()
            .status(200)
            .header("content-type", "text/event-stream")
            .body(Body::from(format!("data: {CHUNK_1}\n\ndata: {CHUNK_2}\n\n")))
            .expect("finished stream response"),
        Behaviour::CutStream => {
            // The pause lets the status line, headers and first chunk reach the proxy
            // before the cut, so the stream has really opened.
            let parts = futures_util::stream::unfold(0u8, |step| async move {
                match step {
                    0 => Some((Ok(Bytes::from(format!("data: {CHUNK_1}\n\n"))), 1)),
                    1 => {
                        tokio::time::sleep(Duration::from_millis(200)).await;
                        Some((Err(std::io::Error::other("synthetic connection cut")), 2))
                    }
                    _ => None,
                }
            });
            Response::builder()
                .status(200)
                .header("content-type", "text/event-stream")
                .body(Body::from_stream(parts))
                .expect("cut stream response")
        }
    }
}

fn json_response(status: u16, body: &'static str) -> Response {
    Response::builder()
        .status(status)
        .header("content-type", "application/json")
        .body(Body::from(body))
        .expect("json response")
}

// ── Proxy under test ───────────────────────────────────────────────────────

struct Group<'a> {
    upstreams: &'a [&'a Upstream],
    max_retries: u32,
    fallback: bool,
    timeout_secs: Option<u64>,
}

fn config(group: &Group<'_>) -> ProxyConfig {
    let mut toml = format!(
        "[general]\nmaster_key = \"sk-master\"\nmax_retries = {}\n",
        group.max_retries
    );
    // The synthetic upstreams listen on 127.0.0.1, which the default `deny_private`
    // outbound policy refuses; a trusted test environment opts out explicitly.
    toml.push_str("\n[security]\noutbound_policy = \"off\"\n");
    if group.fallback {
        toml.push_str("\n[routing]\nstrategy = \"fallback\"\n");
    }
    for upstream in group.upstreams {
        toml.push_str(&format!(
            "\n[[models]]\nname = \"test-model\"\nprovider_model = \"openai/gpt-4o\"\napi_key = \"{UPSTREAM_KEY}\"\nbase_url = \"{}\"\n",
            upstream.url
        ));
        if let Some(timeout) = group.timeout_secs {
            toml.push_str(&format!("timeout_secs = {timeout}\n"));
        }
    }
    ProxyConfig::from_toml_str(&toml).expect("test proxy config")
}

fn single(upstream: &Upstream, max_retries: u32) -> ProxyConfig {
    config(&Group {
        upstreams: &[upstream],
        max_retries,
        fallback: false,
        timeout_secs: None,
    })
}

async fn serve(server: ProxyServer) -> String {
    let (router, _tasks) = server.into_router().await.expect("proxy router");
    serve_router(router).await
}

async fn serve_router(router: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind proxy");
    let url = format!("http://{}", listener.local_addr().expect("proxy addr"));
    tokio::spawn(async move {
        axum::serve(listener, router).await.expect("proxy serve");
    });
    url
}

async fn start_proxy(config: ProxyConfig) -> String {
    serve(ProxyServer::new(config)).await
}

fn chat_body(stream: bool) -> Value {
    json!({"model": "test-model", "messages": [{"role": "user", "content": PROMPT}], "stream": stream})
}

async fn post(proxy: &str, path: &str, headers: &[(&str, &str)], body: &Value) -> reqwest::Response {
    let mut request = reqwest::Client::new()
        .post(format!("{proxy}{path}"))
        .bearer_auth("sk-master")
        .json(body);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    request.send().await.expect("request reaches the proxy")
}

async fn chat(proxy: &str, headers: &[(&str, &str)], body: &Value) -> reqwest::Response {
    post(proxy, "/v1/chat/completions", headers, body).await
}

fn header(response: &reqwest::Response, name: &str) -> Option<String> {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(ToOwned::to_owned)
}

/// The data payloads of an SSE body, without the closing `[DONE]`.
fn sse_payloads(text: &str) -> Vec<Value> {
    text.split("\n\n")
        .filter_map(|event| event.lines().find_map(|line| line.strip_prefix("data:")))
        .map(str::trim)
        .filter(|data| !data.is_empty() && *data != "[DONE]")
        .map(|data| serde_json::from_str(data).unwrap_or(Value::String(data.to_owned())))
        .collect()
}

fn is_error_payload(payload: &Value) -> bool {
    payload.get("error").is_some()
}

// ── Captured structured records ────────────────────────────────────────────

/// A minimal subscriber that keeps every event as `target field=value ...`.
/// Installed once as the process-wide default, so it sees events from every test
/// thread; each test reads only the records of its own model alias.
#[derive(Clone, Default)]
struct Capture {
    lines: Arc<Mutex<Vec<String>>>,
}

struct LineVisitor<'a>(&'a mut String);

impl tracing::field::Visit for LineVisitor<'_> {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        use std::fmt::Write;
        let _ = write!(self.0, " {}={:?}", field.name(), value);
    }
}

impl tracing::Subscriber for Capture {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        let mut line = event.metadata().target().to_owned();
        event.record(&mut LineVisitor(&mut line));
        self.lines.lock().expect("capture").push(line);
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

impl Capture {
    /// The attempt-policy records emitted for `model`.
    fn records(&self, model: &str) -> Vec<String> {
        self.lines
            .lock()
            .expect("capture")
            .iter()
            .filter(|line| line.starts_with("liter_llm_proxy::attempt_policy") && line.contains(model))
            .cloned()
            .collect()
    }
}

fn capture() -> &'static Capture {
    static CAPTURE: std::sync::OnceLock<Capture> = std::sync::OnceLock::new();
    CAPTURE.get_or_init(|| {
        let capture = Capture::default();
        tracing::subscriber::set_global_default(capture.clone()).expect("no other global subscriber in this binary");
        capture
    })
}

/// A single-deployment config whose model alias is `name`.
fn single_named(upstream: &Upstream, name: &str) -> ProxyConfig {
    ProxyConfig::from_toml_str(&format!(
        "[general]\nmaster_key = \"sk-master\"\nmax_retries = 3\n\n[security]\noutbound_policy = \"off\"\n\n[[models]]\nname = \"{name}\"\nprovider_model = \"openai/gpt-4o\"\napi_key = \"{UPSTREAM_KEY}\"\nbase_url = \"{}\"\n",
        upstream.url
    ))
    .expect("named test proxy config")
}

fn chat_body_for(model: &str) -> Value {
    json!({"model": model, "messages": [{"role": "user", "content": PROMPT}], "stream": false})
}

/// The value of the field `name` in a captured record, matched as a whole field name
/// (so `attempts` never matches `max_attempts`).
fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    line.split(' ')
        .find_map(|part| part.strip_prefix(name)?.strip_prefix('='))
}

/// The finished-request record for `model`; fails unless exactly one was written.
fn finished_record(capture: &Capture, model: &str) -> String {
    let finished: Vec<String> = capture
        .records(model)
        .into_iter()
        .filter(|line| line.contains("attempt policy request finished"))
        .collect();
    assert_eq!(finished.len(), 1, "exactly one record per request: {finished:?}");
    finished.into_iter().next().unwrap_or_default()
}

/// Send `body` as is, with `content_type`, so a test controls every byte.
async fn send_raw(
    proxy: &str,
    method: reqwest::Method,
    path: &str,
    content_type: &str,
    body: String,
) -> reqwest::Response {
    reqwest::Client::new()
        .request(method, format!("{proxy}{path}"))
        .bearer_auth("sk-master")
        .header("content-type", content_type)
        .body(body)
        .send()
        .await
        .expect("request reaches the proxy")
}

// ── ATT-001 / ATT-002: the issue's acceptance pair ─────────────────────────

#[tokio::test]
async fn att_001_strict_request_against_503_makes_exactly_one_attempt() {
    let upstream = Upstream::start(Behaviour::Reply(503, OVERLOADED)).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let response = chat(&proxy, &[(MAX, "1"), (FALLBACK, "false")], &chat_body(false)).await;
    let status = response.status();
    let attempts = header(&response, ATTEMPTS);
    let text = response.text().await.unwrap_or_default();

    assert_eq!(
        upstream.count(),
        1,
        "a strict request must reach the upstream exactly once"
    );
    assert_eq!(
        status,
        StatusCode::SERVICE_UNAVAILABLE,
        "the caller sees the upstream's own status"
    );
    assert!(
        text.contains("synthetic overload"),
        "the caller sees the upstream's real error: {text}"
    );
    assert_eq!(attempts.as_deref(), Some("1"));
}

#[tokio::test]
async fn nc_att_001_same_fixture_without_a_policy_retries_four_times() {
    let upstream = Upstream::start(Behaviour::Reply(503, OVERLOADED)).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let response = chat(&proxy, &[], &chat_body(false)).await;

    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        upstream.count(),
        4,
        "the fixture must show the configured retries without a policy"
    );
}

#[tokio::test]
async fn att_002_ordinary_request_with_three_retries_makes_four_attempts() {
    let upstream = Upstream::start(Behaviour::Reply(503, OVERLOADED)).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let response = chat(&proxy, &[], &chat_body(false)).await;

    assert_eq!(upstream.count(), 4);
    assert!(response.status().is_server_error(), "the caller receives an error");
    assert_eq!(header(&response, ATTEMPTS), None, "no receipt without a policy");
    assert_eq!(header(&response, POLICY), None, "no receipt without a policy");
}

#[tokio::test]
async fn nc_att_002_the_same_fixture_distinguishes_a_strict_request() {
    let upstream = Upstream::start(Behaviour::Reply(503, OVERLOADED)).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let _ = chat(&proxy, &[(MAX, "1")], &chat_body(false)).await;

    assert_eq!(upstream.count(), 1);
}

// ── ATT-003 / ATT-004: ambiguous failures ──────────────────────────────────

fn slow_then_healthy<'a>(slow: &'a Upstream, healthy: &'a Upstream) -> ProxyConfig {
    config(&Group {
        upstreams: &[slow, healthy],
        max_retries: 3,
        fallback: true,
        timeout_secs: Some(1),
    })
}

#[tokio::test]
async fn att_003_timeout_after_connect_is_not_retried_or_failed_over() {
    let slow = Upstream::start(Behaviour::Slow(Duration::from_secs(3))).await;
    let healthy = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let proxy = start_proxy(slow_then_healthy(&slow, &healthy)).await;

    let response = chat(&proxy, &[(MAX, "3")], &chat_body(false)).await;

    assert_eq!(slow.count(), 1, "the slow deployment received the only attempt");
    assert_eq!(
        healthy.count(),
        0,
        "an attempt that may still be running upstream is not sent again"
    );
    assert_eq!(
        response.status(),
        StatusCode::GATEWAY_TIMEOUT,
        "the caller sees a timeout"
    );
    assert_eq!(header(&response, ATTEMPTS).as_deref(), Some("1"));
}

#[tokio::test]
async fn nc_att_003_without_a_policy_the_router_fails_over_after_a_timeout() {
    let slow = Upstream::start(Behaviour::Slow(Duration::from_secs(3))).await;
    let healthy = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let proxy = start_proxy(slow_then_healthy(&slow, &healthy)).await;

    let _ = chat(&proxy, &[], &chat_body(false)).await;

    assert!(slow.count() >= 1, "the fixture must time out the first deployment");
    assert!(
        healthy.count() >= 1,
        "today's failover re-sends the request to the second deployment"
    );
}

#[tokio::test]
async fn att_004_stream_cut_after_opening_is_not_reconnected() {
    let upstream = Upstream::start(Behaviour::CutStream).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let response = chat(&proxy, &[(MAX, "3")], &chat_body(true)).await;
    let attempts = header(&response, ATTEMPTS);
    let payloads = sse_payloads(&response.text().await.unwrap_or_default());

    assert_eq!(upstream.count(), 1);
    assert_eq!(attempts.as_deref(), Some("1"));
    let last = payloads.last().expect("the stream must deliver at least one event");
    assert!(
        is_error_payload(last),
        "the stream must end with an error event: {payloads:?}"
    );
}

#[tokio::test]
async fn nc_att_004_a_complete_stream_ends_without_an_error_event() {
    let upstream = Upstream::start(Behaviour::Stream).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let response = chat(&proxy, &[(MAX, "3")], &chat_body(true)).await;
    let payloads = sse_payloads(&response.text().await.unwrap_or_default());

    assert!(!payloads.is_empty(), "the stream must deliver events");
    assert!(!payloads.iter().any(is_error_payload), "no error event: {payloads:?}");
}

// ── ATT-005 / ATT-006: fallback and the shared budget ──────────────────────

/// A failing first deployment and a healthy second one, no configured retries and a
/// budget of two: only `allow_fallback` decides whether the second deployment runs.
async fn failing_then_healthy_with_fallback(allow: &str) -> (usize, usize, StatusCode, Option<String>) {
    let failing = Upstream::start(Behaviour::Reply(503, OVERLOADED)).await;
    let healthy = Upstream::start(Behaviour::Slow(Duration::ZERO)).await;
    let proxy = start_proxy(config(&Group {
        upstreams: &[&failing, &healthy],
        max_retries: 0,
        fallback: true,
        timeout_secs: None,
    }))
    .await;
    let response = chat(&proxy, &[(MAX, "2"), (FALLBACK, allow)], &chat_body(false)).await;
    (
        failing.count(),
        healthy.count(),
        response.status(),
        header(&response, ATTEMPTS),
    )
}

#[tokio::test]
async fn att_005_no_fallback_to_a_second_deployment() {
    let (failing, healthy, status, attempts) = failing_then_healthy_with_fallback("false").await;

    assert_eq!(failing, 1);
    assert_eq!(
        healthy, 0,
        "allow_fallback=false keeps the request off the second deployment"
    );
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(attempts.as_deref(), Some("1"), "the unused second attempt is not spent");
}

#[tokio::test]
async fn nc_att_005_allowing_fallback_reaches_the_healthy_second_deployment() {
    let (failing, healthy, status, attempts) = failing_then_healthy_with_fallback("true").await;

    assert_eq!(failing, 1);
    assert_eq!(healthy, 1, "the same budget falls back when fallback is allowed");
    assert_eq!(status, StatusCode::OK);
    assert_eq!(attempts.as_deref(), Some("2"));
}

async fn shared_budget(max_attempts: &str) -> (usize, Option<String>) {
    let first = Upstream::start(Behaviour::Reply(503, OVERLOADED)).await;
    let second = Upstream::start(Behaviour::Reply(503, OVERLOADED)).await;
    let proxy = start_proxy(config(&Group {
        upstreams: &[&first, &second],
        max_retries: 3,
        fallback: true,
        timeout_secs: None,
    }))
    .await;
    let response = chat(&proxy, &[(MAX, max_attempts)], &chat_body(false)).await;
    (first.count() + second.count(), header(&response, ATTEMPTS))
}

#[tokio::test]
async fn att_006_a_budget_of_two_is_shared_across_deployments() {
    let (total, attempts) = shared_budget("2").await;
    assert_eq!(total, 2);
    assert_eq!(attempts.as_deref(), Some("2"));
}

#[tokio::test]
async fn nc_att_006_the_group_ceiling_spends_every_attempt() {
    let (total, attempts) = shared_budget("8").await;
    assert_eq!(total, 8, "the budget value, not the fixture, governs the count");
    assert_eq!(attempts.as_deref(), Some("8"));
}

// ── ATT-007 / ATT-008 / ATT-014: validation ────────────────────────────────

#[tokio::test]
async fn att_007_a_value_above_the_ceiling_is_refused_before_io() {
    let upstream = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let response = chat(&proxy, &[(MAX, "9")], &chat_body(false)).await;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(text.contains("ceiling of 4"), "the refusal names the ceiling: {text}");
    assert_eq!(upstream.count(), 0);
}

#[tokio::test]
async fn nc_att_007_a_value_equal_to_the_ceiling_is_accepted() {
    let upstream = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let response = chat(&proxy, &[(MAX, "4")], &chat_body(false)).await;

    assert_eq!(response.status(), StatusCode::OK);
    assert!(upstream.count() >= 1);
}

#[tokio::test]
async fn att_008_malformed_and_conflicting_values_are_refused_before_io() {
    let upstream = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    for value in ["0", "abc"] {
        let response = chat(&proxy, &[(MAX, value)], &chat_body(false)).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{value} must be refused");
    }
    let mut conflicting = chat_body(false);
    conflicting["max_attempts"] = json!(2);
    let response = chat(&proxy, &[(MAX, "1")], &conflicting).await;
    assert_eq!(
        response.status(),
        StatusCode::BAD_REQUEST,
        "differing header and body must be refused"
    );

    assert_eq!(upstream.count(), 0);
}

#[tokio::test]
async fn nc_att_008_agreeing_header_and_body_are_accepted() {
    let upstream = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let mut body = chat_body(false);
    body["max_attempts"] = json!(1);
    let response = chat(&proxy, &[(MAX, "1")], &body).await;

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(upstream.count(), 1);
}

#[tokio::test]
async fn att_014_allow_fallback_on_a_single_deployment_is_a_no_op() {
    let upstream = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let response = chat(&proxy, &[(MAX, "1"), (FALLBACK, "true")], &chat_body(false)).await;

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header(&response, ATTEMPTS).as_deref(), Some("1"));
}

#[tokio::test]
async fn nc_att_014_a_non_boolean_allow_fallback_is_refused() {
    let upstream = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let response = chat(&proxy, &[(MAX, "1"), (FALLBACK, "yes")], &chat_body(false)).await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(upstream.count(), 0);
}

// ── ATT-009 / ATT-011: receipts and the structured record ──────────────────

#[tokio::test]
async fn att_009_strict_success_receipt_and_payload_free_record() {
    const MODEL: &str = "record-model-att-009";
    let capture = capture();
    let upstream = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let proxy = start_proxy(single_named(&upstream, MODEL)).await;

    let response = chat(&proxy, &[(MAX, "1")], &chat_body_for(MODEL)).await;
    let attempts = header(&response, ATTEMPTS);
    let policy = header(&response, POLICY).unwrap_or_default();
    assert_eq!(response.status(), StatusCode::OK);
    let _ = response.text().await;

    assert_eq!(attempts.as_deref(), Some("1"));
    assert!(policy.contains("max_attempts=1"), "policy receipt: {policy}");
    let record = finished_record(capture, MODEL);
    assert_eq!(field(&record, "attempts"), Some("1"), "{record}");
    assert_eq!(field(&record, "outcome"), Some("\"success\""), "{record}");
    let records = capture.records(MODEL);
    for line in &records {
        assert!(!line.contains(PROMPT), "the record must not contain the prompt: {line}");
        assert!(
            !line.contains(UPSTREAM_KEY),
            "the record must not contain the API key: {line}"
        );
    }
}

#[tokio::test]
async fn nc_att_009_a_request_without_a_policy_emits_no_record_or_receipt() {
    const MODEL: &str = "record-model-nc-att-009";
    let capture = capture();
    let upstream = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let proxy = start_proxy(single_named(&upstream, MODEL)).await;

    let response = chat(&proxy, &[], &chat_body_for(MODEL)).await;

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header(&response, ATTEMPTS), None);
    assert_eq!(header(&response, POLICY), None);
    let _ = response.text().await;
    assert!(capture.records(MODEL).is_empty());
}

#[tokio::test]
async fn att_011_strict_streaming_success_reports_one_attempt() {
    let upstream = Upstream::start(Behaviour::Stream).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let response = chat(&proxy, &[(MAX, "1")], &chat_body(true)).await;
    let attempts = header(&response, ATTEMPTS);
    let text = response.text().await.unwrap_or_default();

    assert_eq!(attempts.as_deref(), Some("1"));
    assert!(text.contains("[DONE]"), "the stream completes normally: {text}");
    assert!(!sse_payloads(&text).iter().any(is_error_payload));
}

#[tokio::test]
async fn nc_att_011_a_stream_without_a_policy_has_no_receipt() {
    let upstream = Upstream::start(Behaviour::Stream).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let response = chat(&proxy, &[], &chat_body(true)).await;

    assert_eq!(header(&response, ATTEMPTS), None);
}

// ── ATT-010 / ATT-013: nothing internal reaches the upstream ───────────────

#[tokio::test]
async fn att_010_no_proxy_attempt_header_reaches_the_upstream() {
    let upstream = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let _ = chat(&proxy, &[(MAX, "2"), (FALLBACK, "false")], &chat_body(false)).await;
    let received = upstream.received();

    assert!(!received.is_empty(), "the upstream must have received the request");
    for request in &received {
        let leaked: Vec<&String> = request
            .header_names
            .iter()
            .filter(|name| name.starts_with("x-liter-llm-"))
            .collect();
        assert!(leaked.is_empty(), "internal headers reached the upstream: {leaked:?}");
    }
}

#[tokio::test]
async fn nc_att_010_the_fixture_records_request_headers() {
    let upstream = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let _ = chat(&proxy, &[], &chat_body(false)).await;
    let received = upstream.received();

    assert!(!received.is_empty());
    assert!(received[0].header_names.iter().any(|name| name == "authorization"));
}

#[tokio::test]
async fn att_013_body_fields_carry_the_policy_and_are_not_forwarded() {
    let upstream = Upstream::start(Behaviour::Reply(503, OVERLOADED)).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let mut body = chat_body(false);
    body["max_attempts"] = json!(1);
    body["allow_fallback"] = json!(false);
    let response = chat(&proxy, &[], &body).await;
    let received = upstream.received();

    assert_eq!(received.len(), 1);
    assert!(received[0].body.get("max_attempts").is_none());
    assert!(received[0].body.get("allow_fallback").is_none());
    assert!(
        received[0].body.get("messages").is_some(),
        "the fixture parsed the forwarded body"
    );
    assert_eq!(header(&response, ATTEMPTS).as_deref(), Some("1"));
}

#[tokio::test]
async fn nc_att_013_other_unknown_body_fields_are_still_refused() {
    let upstream = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let mut body = chat_body(false);
    body["bogus_field"] = json!(1);
    let response = chat(&proxy, &[], &body).await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(upstream.count(), 0);
}

// ── ATT-012: pools the proxy cannot count ──────────────────────────────────

async fn factory_proxy(upstream: &Upstream) -> String {
    let server = ProxyServer::new(single(upstream, 3)).with_service_factory(|entry, _config| {
        let mut builder = liter_llm::ClientConfigBuilder::new(entry.api_key.as_deref().unwrap_or(""));
        if let Some(url) = &entry.base_url {
            builder = builder.base_url(url);
        }
        liter_llm::DefaultClient::new(builder.max_retries(0).build(), Some(&entry.provider_model))
            .map_err(|error| error.to_string())
    });
    serve(server).await
}

#[tokio::test]
async fn att_012_policy_on_a_factory_built_pool_is_refused_before_io() {
    let upstream = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let proxy = factory_proxy(&upstream).await;

    let response = chat(&proxy, &[(MAX, "1")], &chat_body(false)).await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(upstream.count(), 0);
}

#[tokio::test]
async fn nc_att_012_the_factory_pool_serves_requests_without_a_policy() {
    let upstream = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let proxy = factory_proxy(&upstream).await;

    let response = chat(&proxy, &[], &chat_body(false)).await;

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(upstream.count(), 1);
}

// ── RG-001 .. RG-004: entry points that cannot enforce a policy ────────────

fn embed_body() -> Value {
    json!({"model": "test-model", "input": "hello"})
}

#[tokio::test]
async fn rg_001_embeddings_with_a_policy_is_refused_before_io() {
    let upstream = Upstream::start(Behaviour::Reply(200, EMBED_OK)).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let response = post(&proxy, "/v1/embeddings", &[(MAX, "1")], &embed_body()).await;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(text.contains("unsupported"), "the refusal names the reason: {text}");
    assert_eq!(upstream.count(), 0);
}

#[tokio::test]
async fn nc_rg_001_embeddings_without_a_policy_reach_the_upstream() {
    let upstream = Upstream::start(Behaviour::Reply(200, EMBED_OK)).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let _ = post(&proxy, "/v1/embeddings", &[], &embed_body()).await;

    assert_eq!(upstream.count(), 1);
}

fn responses_body() -> Value {
    json!({"model": "test-model", "input": "hello"})
}

#[tokio::test]
async fn rg_002_responses_api_with_a_policy_is_refused_before_io() {
    let upstream = Upstream::start(Behaviour::Reply(200, "{}")).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let response = post(&proxy, "/v1/responses", &[(MAX, "1")], &responses_body()).await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(upstream.count(), 0);
}

#[tokio::test]
async fn nc_rg_002_responses_api_without_a_policy_reaches_the_upstream() {
    let upstream = Upstream::start(Behaviour::Reply(200, "{}")).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let _ = post(&proxy, "/v1/responses", &[], &responses_body()).await;

    assert!(upstream.count() >= 1);
}

/// Serve the MCP tools over streamable HTTP exactly as `liter-llm mcp --transport http` does.
async fn start_mcp(config: ProxyConfig) -> String {
    use arc_swap::ArcSwap;
    use liter_llm_proxy::auth::{KeyContext, KeyStore, validate_api_key};
    use liter_llm_proxy::file_store::FileStore;
    use liter_llm_proxy::mcp::{LiterLlmMcp, McpTransportKind};
    use liter_llm_proxy::secrets::{EnvVarSecretManager, SecretManagerRegistry};
    use liter_llm_proxy::service_pool::ServicePool;
    use liter_llm_proxy::state::AppState;
    use rmcp::transport::streamable_http_server::StreamableHttpService;
    use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;

    // This path bypasses ProxyServer, so the process-wide outbound policy left by an
    // earlier test would still apply; set it to match the config's trusted opt-out.
    liter_llm::provider::set_outbound_policy(liter_llm::provider::OutboundPolicy::Off);
    let service_pool = Arc::new(ServicePool::from_config(&config, None).expect("service pool"));
    let key_store = Arc::new(KeyStore::from_config(config.general.master_key.clone(), &config.keys));
    let file_store =
        Arc::new(FileStore::from_config(config.files.as_ref().unwrap_or(&Default::default())).expect("file store"));
    let state = AppState {
        key_store: key_store.clone(),
        key_resolver: key_store,
        guardrails: service_pool.guardrails(),
        service_pool: service_pool.clone(),
        file_store: file_store.clone(),
        config: Arc::new(ArcSwap::new(Arc::new(config))),
        secret_registry: Arc::new(
            SecretManagerRegistry::builder()
                .register("env", Arc::new(EnvVarSecretManager::new()))
                .default_backend(Arc::new(EnvVarSecretManager::new()))
                .build(),
        ),
        shutdown: None,
        readiness_probes: Default::default(),
        usage_sink: None,
    };
    let mcp = StreamableHttpService::new(
        move || {
            Ok(LiterLlmMcp::new(
                service_pool.clone(),
                file_store.clone(),
                KeyContext::master(),
                McpTransportKind::Http,
            ))
        },
        LocalSessionManager::default().into(),
        Default::default(),
    );
    let router = Router::new()
        .nest_service("/mcp", mcp)
        .layer(axum::middleware::from_fn_with_state(state.clone(), validate_api_key))
        .with_state(state);
    serve_router(router).await
}

/// Send one JSON-RPC message to the MCP endpoint; returns the session id and the
/// JSON-RPC reply (`Value::Null` for a notification).
async fn mcp_send(
    url: &str,
    session: Option<&str>,
    headers: &[(&str, &str)],
    message: &Value,
) -> (Option<String>, Value) {
    let mut request = reqwest::Client::new()
        .post(format!("{url}/mcp"))
        .bearer_auth("sk-master")
        .header("accept", "application/json, text/event-stream")
        .json(message);
    if let Some(session) = session {
        request = request.header("mcp-session-id", session);
    }
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = request.send().await.expect("MCP request");
    let session = header(&response, "mcp-session-id");
    let text = response.text().await.unwrap_or_default();
    let reply = text
        .lines()
        .filter_map(|line| line.strip_prefix("data:"))
        .chain(std::iter::once(text.as_str()))
        .filter_map(|data| serde_json::from_str::<Value>(data.trim()).ok())
        .find(|value| value.get("id").is_some())
        .unwrap_or(Value::Null);
    (session, reply)
}

async fn mcp_chat(url: &str, arguments: Value) -> Value {
    mcp_tool(url, "chat", arguments).await
}

async fn mcp_tool(url: &str, tool: &str, arguments: Value) -> Value {
    mcp_tool_with_headers(url, tool, arguments, &[]).await
}

async fn mcp_tool_with_headers(url: &str, tool: &str, arguments: Value, headers: &[(&str, &str)]) -> Value {
    let initialize = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "attempt-policy-test", "version": "0"}
    }});
    let (session, init_reply) = mcp_send(url, None, &[], &initialize).await;
    assert!(
        init_reply.get("result").is_some(),
        "MCP initialize must succeed: {init_reply}"
    );
    let session = session.expect("the MCP server must assign a session");
    let _ = mcp_send(
        url,
        Some(&session),
        &[],
        &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    )
    .await;
    let call =
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": tool, "arguments": arguments}});
    mcp_send(url, Some(&session), headers, &call).await.1
}

fn mcp_chat_arguments() -> Value {
    json!({"model": "test-model", "messages": [{"role": "user", "content": "hi"}]})
}

fn mcp_reply_is_error(reply: &Value) -> bool {
    reply.get("error").is_some() || reply["result"]["isError"] == json!(true)
}

#[tokio::test]
async fn rg_003_mcp_chat_with_a_policy_argument_is_refused_before_io() {
    let upstream = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let mcp = start_mcp(single(&upstream, 3)).await;

    let mut arguments = mcp_chat_arguments();
    arguments["max_attempts"] = json!(1);
    let reply = mcp_chat(&mcp, arguments).await;

    assert!(mcp_reply_is_error(&reply), "the tool call must fail: {reply}");
    assert!(
        reply.to_string().contains("unsupported"),
        "the error names the reason: {reply}"
    );
    assert_eq!(upstream.count(), 0);
}

#[tokio::test]
async fn nc_rg_003_mcp_chat_without_a_policy_reaches_the_upstream() {
    let upstream = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let mcp = start_mcp(single(&upstream, 3)).await;

    let reply = mcp_chat(&mcp, mcp_chat_arguments()).await;

    assert!(!mcp_reply_is_error(&reply), "the tool call must succeed: {reply}");
    assert_eq!(upstream.count(), 1);
}

#[tokio::test]
async fn rg_004_requests_without_a_policy_are_unaffected() {
    let upstream = Upstream::start(Behaviour::Reply(200, EMBED_OK)).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let response = post(&proxy, "/v1/embeddings", &[], &embed_body()).await;

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(upstream.count(), 1);
}

#[tokio::test]
async fn nc_rg_004_the_same_request_with_a_policy_is_refused() {
    let upstream = Upstream::start(Behaviour::Reply(200, EMBED_OK)).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let response = post(&proxy, "/v1/embeddings", &[(MAX, "1")], &embed_body()).await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(upstream.count(), 0);
}

// ── Review regressions (B5 repair 3: cross-model review findings) ──────────

fn mcp_embed_arguments() -> Value {
    json!({"model": "test-model", "input": "hi"})
}

/// Finding 2: every MCP tool, not only chat, refuses a policy before any upstream request.
#[tokio::test]
async fn rv_001_mcp_embed_with_a_policy_argument_is_refused_before_io() {
    let upstream = Upstream::start(Behaviour::Reply(200, EMBED_OK)).await;
    let mcp = start_mcp(single(&upstream, 3)).await;

    let mut arguments = mcp_embed_arguments();
    arguments["allow_fallback"] = json!(false);
    let reply = mcp_tool(&mcp, "embed", arguments).await;

    assert!(mcp_reply_is_error(&reply), "the tool call must fail: {reply}");
    assert!(
        reply.to_string().contains("unsupported"),
        "the error names the reason: {reply}"
    );
    assert_eq!(upstream.count(), 0);
}

#[tokio::test]
async fn nc_rv_001_mcp_embed_without_a_policy_reaches_the_upstream() {
    let upstream = Upstream::start(Behaviour::Reply(200, EMBED_OK)).await;
    let mcp = start_mcp(single(&upstream, 3)).await;

    let reply = mcp_tool(&mcp, "embed", mcp_embed_arguments()).await;

    assert!(!mcp_reply_is_error(&reply), "the tool call must succeed: {reply}");
    assert_eq!(upstream.count(), 1);
}

/// Finding 2: an explicit `null` still names a policy.
#[tokio::test]
async fn rv_002_mcp_chat_with_a_null_policy_argument_is_refused_before_io() {
    let upstream = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let mcp = start_mcp(single(&upstream, 3)).await;

    let mut arguments = mcp_chat_arguments();
    arguments["max_attempts"] = Value::Null;
    let reply = mcp_chat(&mcp, arguments).await;

    assert!(mcp_reply_is_error(&reply), "the tool call must fail: {reply}");
    assert_eq!(upstream.count(), 0);
}

/// Finding 3: a valid policy on a malformed chat body still gets the receipt and the record.
#[tokio::test]
async fn rv_003_malformed_body_with_a_policy_gets_a_zero_attempt_receipt() {
    const MODEL: &str = "record-model-rv-003";
    let capture = capture();
    let upstream = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let proxy = start_proxy(single_named(&upstream, MODEL)).await;

    let body = json!({"model": MODEL, "messages": "not a list"});
    let response = chat(&proxy, &[(MAX, "1")], &body).await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(header(&response, ATTEMPTS).as_deref(), Some("0"));
    assert!(header(&response, POLICY).is_some_and(|policy| policy.contains("max_attempts=1")));
    let _ = response.text().await;
    assert_eq!(upstream.count(), 0);
    let record = finished_record(capture, MODEL);
    assert_eq!(field(&record, "attempts"), Some("0"), "{record}");
    assert_eq!(field(&record, "outcome"), Some("\"error\""), "{record}");
}

#[tokio::test]
async fn nc_rv_003_malformed_body_without_a_policy_has_no_receipt() {
    let upstream = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let body = json!({"model": "test-model", "messages": "not a list"});
    let response = chat(&proxy, &[], &body).await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(header(&response, ATTEMPTS), None);
    assert_eq!(upstream.count(), 0);
}

/// The first deployment answers 503 and then hangs; the second is healthy. An admitted
/// deployment spends the remaining budget on its own retries, so both attempts land on
/// the first one and the second deployment is refused, which reports the ledger's error.
fn fail_then_slow_then_healthy<'a>(flaky: &'a Upstream, healthy: &'a Upstream) -> ProxyConfig {
    config(&Group {
        upstreams: &[flaky, healthy],
        max_retries: 3,
        fallback: true,
        timeout_secs: Some(1),
    })
}

/// Finding 4: a 503, then an in-flight timeout, reports the timeout, not the earlier 503.
#[tokio::test]
async fn rv_004_a_timeout_after_an_earlier_503_is_reported_as_a_timeout() {
    let flaky = Upstream::start(Behaviour::FailThenSlow(Duration::from_secs(3))).await;
    let healthy = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let proxy = start_proxy(fail_then_slow_then_healthy(&flaky, &healthy)).await;

    let response = chat(&proxy, &[(MAX, "2")], &chat_body(false)).await;

    assert_eq!(flaky.count(), 2, "the 503 and the timed-out retry");
    assert_eq!(
        healthy.count(),
        0,
        "an attempt that may still be running upstream is not sent again"
    );
    assert_eq!(
        response.status(),
        StatusCode::GATEWAY_TIMEOUT,
        "the last failure was a timeout"
    );
    assert_eq!(header(&response, ATTEMPTS).as_deref(), Some("2"));
}

#[tokio::test]
async fn nc_rv_004_a_budget_of_one_stops_at_the_503() {
    let flaky = Upstream::start(Behaviour::FailThenSlow(Duration::from_secs(3))).await;
    let healthy = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let proxy = start_proxy(fail_then_slow_then_healthy(&flaky, &healthy)).await;

    let response = chat(&proxy, &[(MAX, "1"), (FALLBACK, "false")], &chat_body(false)).await;

    assert_eq!(flaky.count(), 1);
    assert_eq!(healthy.count(), 0);
    assert_eq!(
        response.status(),
        StatusCode::SERVICE_UNAVAILABLE,
        "the only failure was the 503"
    );
}

/// Re-review finding 1: over HTTP, an MCP tool call whose policy is only in the
/// request headers is refused before any upstream request.
#[tokio::test]
async fn rv_005_mcp_chat_with_a_policy_header_is_refused_before_io() {
    let upstream = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let mcp = start_mcp(single(&upstream, 3)).await;

    let reply = mcp_tool_with_headers(&mcp, "chat", mcp_chat_arguments(), &[(MAX, "1")]).await;

    assert!(mcp_reply_is_error(&reply), "the tool call must fail: {reply}");
    assert!(
        reply.to_string().contains("unsupported"),
        "the refusal names the reason: {reply}"
    );
    assert_eq!(upstream.count(), 0, "refused before any upstream request");
}

#[tokio::test]
async fn nc_rv_005_mcp_chat_without_a_policy_header_reaches_the_upstream() {
    let upstream = Upstream::start(Behaviour::Reply(200, CHAT_OK)).await;
    let mcp = start_mcp(single(&upstream, 3)).await;

    let reply = mcp_tool_with_headers(&mcp, "chat", mcp_chat_arguments(), &[("x-unrelated", "1")]).await;

    assert!(!mcp_reply_is_error(&reply), "the tool call must succeed: {reply}");
    assert_eq!(upstream.count(), 1);
}

/// A server deadline (`[server] request_timeout_secs`) shorter than the model timeout.
fn behind_a_short_server_deadline(upstream: &Upstream) -> ProxyConfig {
    let toml = format!(
        "[general]\nmaster_key = \"sk-master\"\nmax_retries = 0\n\n[server]\nrequest_timeout_secs = 1\n\n[security]\noutbound_policy = \"off\"\n\n[[models]]\nname = \"test-model\"\nprovider_model = \"openai/gpt-4o\"\napi_key = \"{UPSTREAM_KEY}\"\nbase_url = \"{}\"\ntimeout_secs = 30\n",
        upstream.url
    );
    ProxyConfig::from_toml_str(&toml).expect("test proxy config")
}

/// Re-review finding 2: when the server deadline cancels a policy request, the 504
/// still carries the receipt.
#[tokio::test]
async fn rv_006_the_server_deadline_keeps_the_receipt() {
    let upstream = Upstream::start(Behaviour::Slow(Duration::from_secs(3))).await;
    let proxy = start_proxy(behind_a_short_server_deadline(&upstream)).await;

    let response = chat(&proxy, &[(MAX, "1")], &chat_body(false)).await;

    assert_eq!(response.status(), StatusCode::GATEWAY_TIMEOUT);
    assert_eq!(upstream.count(), 1);
    assert_eq!(header(&response, ATTEMPTS).as_deref(), Some("1"));
    assert!(
        header(&response, POLICY).is_some_and(|policy| policy.contains("max_attempts=1")),
        "the policy receipt is present"
    );
}

#[tokio::test]
async fn nc_rv_006_the_server_deadline_without_a_policy_has_no_receipt() {
    let upstream = Upstream::start(Behaviour::Slow(Duration::from_secs(3))).await;
    let proxy = start_proxy(behind_a_short_server_deadline(&upstream)).await;

    let response = chat(&proxy, &[], &chat_body(false)).await;

    assert_eq!(response.status(), StatusCode::GATEWAY_TIMEOUT);
    assert_eq!(header(&response, ATTEMPTS), None);
    assert_eq!(header(&response, POLICY), None);
}

// ── Review round 3 ─────────────────────────────────────────────────────────

/// Round-3 finding 1: a route whose handler never reads a body still refuses a
/// policy sent only as a top-level body field.
#[tokio::test]
async fn rv_007_a_body_only_policy_on_the_cancel_route_is_refused_before_io() {
    let upstream = Upstream::start(Behaviour::Reply(200, "{}")).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let response = post(&proxy, "/v1/responses/resp_1/cancel", &[], &json!({"max_attempts": 1})).await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(upstream.count(), 0);
}

#[tokio::test]
async fn nc_rv_007_the_cancel_route_without_a_policy_reaches_the_upstream() {
    let upstream = Upstream::start(Behaviour::Reply(200, "{}")).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let response = post(
        &proxy,
        "/v1/responses/resp_1/cancel",
        &[],
        &json!({"note": "max_attempts"}),
    )
    .await;
    let body = response.text().await.expect("response body");

    // The fixture's "{}" is not a valid response object, so the proxy may report a
    // decoding error; what matters is that the cancel reached the upstream and was
    // not refused as an attempt policy.
    assert!(upstream.count() >= 1, "the cancel reached the upstream: {body}");
    assert!(!body.contains("attempt policies"), "not refused as a policy: {body}");
}

async fn failing_then_healthy(max_retries: u32) -> (usize, usize, StatusCode, Option<String>) {
    let failing = Upstream::start(Behaviour::Reply(503, OVERLOADED)).await;
    let healthy = Upstream::start(Behaviour::Slow(Duration::ZERO)).await;
    let proxy = start_proxy(config(&Group {
        upstreams: &[&failing, &healthy],
        max_retries,
        fallback: true,
        timeout_secs: None,
    }))
    .await;
    let response = chat(&proxy, &[(MAX, "2")], &chat_body(false)).await;
    (
        failing.count(),
        healthy.count(),
        response.status(),
        header(&response, ATTEMPTS),
    )
}

/// Round-3 finding 2: with no configured retries, a budget of two falls back to the
/// healthy deployment instead of retrying the failing one.
#[tokio::test]
async fn rv_008_the_budget_never_adds_retries_the_operator_did_not_configure() {
    let (failing, healthy, status, attempts) = failing_then_healthy(0).await;
    assert_eq!(failing, 1, "the failing deployment is tried once");
    assert_eq!(healthy, 1, "the request falls back to the healthy deployment");
    assert_eq!(status, StatusCode::OK);
    assert_eq!(attempts.as_deref(), Some("2"));
}

#[tokio::test]
async fn nc_rv_008_a_configured_retry_is_spent_on_the_same_deployment() {
    let (failing, healthy, status, attempts) = failing_then_healthy(1).await;
    assert_eq!(failing, 2, "the configured retry stays on the first deployment");
    assert_eq!(healthy, 0);
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(attempts.as_deref(), Some("2"));
}

// ── Repair 8: the consolidated sweep list (review/sweep-r5/triage.json) ────

/// Whether a reply is the attempt-policy refusal.
fn is_policy_refusal(body: &str) -> bool {
    body.contains("attempt policies")
}

/// R4-1: a policy key spelled with a JSON escape is still the key.
#[tokio::test]
async fn rv_009_an_escaped_policy_key_on_the_cancel_route_is_refused_before_io() {
    let upstream = Upstream::start(Behaviour::Reply(200, "{}")).await;
    let proxy = start_proxy(single(&upstream, 3)).await;
    let body = ["{\"max", "\\", "u005fattempts\": 1}"].concat();

    let response = send_raw(
        &proxy,
        reqwest::Method::POST,
        "/v1/responses/resp_1/cancel",
        "application/json",
        body,
    )
    .await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(upstream.count(), 0);
}

#[tokio::test]
async fn nc_rv_009_an_escape_in_an_ordinary_value_reaches_the_upstream() {
    let upstream = Upstream::start(Behaviour::Reply(200, "{}")).await;
    let proxy = start_proxy(single(&upstream, 3)).await;
    let body = ["{\"note\": \"a", "\\", "u0062\"}"].concat();

    let response = send_raw(
        &proxy,
        reqwest::Method::POST,
        "/v1/responses/resp_1/cancel",
        "application/json",
        body,
    )
    .await;
    let text = response.text().await.expect("response body");

    assert!(upstream.count() >= 1, "the cancel reached the upstream: {text}");
    assert!(!is_policy_refusal(&text), "not refused as a policy: {text}");
}

/// S-2: a body the JSON parser rejects cannot hide a literal policy key.
#[tokio::test]
async fn rv_010_a_policy_key_in_an_unparseable_object_is_refused_before_io() {
    let upstream = Upstream::start(Behaviour::Reply(200, "{}")).await;
    let proxy = start_proxy(single(&upstream, 3)).await;
    let body = format!("{{\"max_attempts\": 1, \"x\": {}{}}}", "[".repeat(200), "]".repeat(200));

    let response = send_raw(
        &proxy,
        reqwest::Method::POST,
        "/v1/responses/resp_1/cancel",
        "application/json",
        body,
    )
    .await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(upstream.count(), 0);
}

#[tokio::test]
async fn nc_rv_010_a_deeply_nested_body_without_a_policy_reaches_the_upstream() {
    let upstream = Upstream::start(Behaviour::Reply(200, "{}")).await;
    let proxy = start_proxy(single(&upstream, 3)).await;
    let body = format!("{{\"x\": {}{}}}", "[".repeat(200), "]".repeat(200));

    let response = send_raw(
        &proxy,
        reqwest::Method::POST,
        "/v1/responses/resp_1/cancel",
        "application/json",
        body,
    )
    .await;
    let text = response.text().await.expect("response body");

    assert!(upstream.count() >= 1, "the cancel reached the upstream: {text}");
    assert!(!is_policy_refusal(&text), "not refused as a policy: {text}");
}

/// S-1: a multipart label does not exempt a body from the check.
#[tokio::test]
async fn rv_011_a_policy_body_labelled_multipart_is_refused_before_io() {
    let upstream = Upstream::start(Behaviour::Reply(200, "{}")).await;
    let proxy = start_proxy(single(&upstream, 3)).await;
    let body = r#"{"max_attempts": 1}"#.to_owned();

    let response = send_raw(
        &proxy,
        reqwest::Method::POST,
        "/v1/responses/resp_1/cancel",
        "multipart/form-data; boundary=x",
        body,
    )
    .await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(upstream.count(), 0);
}

#[tokio::test]
async fn nc_rv_011_a_multipart_labelled_body_without_a_policy_reaches_the_upstream() {
    let upstream = Upstream::start(Behaviour::Reply(200, "{}")).await;
    let proxy = start_proxy(single(&upstream, 3)).await;
    let body = r#"{"note": "max_attempts"}"#.to_owned();

    let response = send_raw(
        &proxy,
        reqwest::Method::POST,
        "/v1/responses/resp_1/cancel",
        "multipart/form-data; boundary=x",
        body,
    )
    .await;
    let text = response.text().await.expect("response body");

    assert!(upstream.count() >= 1, "the cancel reached the upstream: {text}");
    assert!(!is_policy_refusal(&text), "not refused as a policy: {text}");
}

/// R4-2: the realtime handshake refuses a policy sent in its body.
#[tokio::test]
async fn rv_012_a_policy_body_on_the_realtime_handshake_is_refused() {
    let upstream = Upstream::start(Behaviour::Reply(200, "{}")).await;
    let proxy = start_proxy(single(&upstream, 3)).await;
    let body = r#"{"max_attempts": 1}"#.to_owned();

    let response = send_raw(&proxy, reqwest::Method::GET, "/v1/realtime", "application/json", body).await;
    let status = response.status();
    let text = response.text().await.expect("response body");

    assert_eq!(status, StatusCode::BAD_REQUEST, "{text}");
    assert!(is_policy_refusal(&text), "refused as a policy: {text}");
    assert_eq!(upstream.count(), 0);
}

#[tokio::test]
async fn nc_rv_012_a_realtime_handshake_without_a_policy_is_not_refused_as_one() {
    let upstream = Upstream::start(Behaviour::Reply(200, "{}")).await;
    let proxy = start_proxy(single(&upstream, 3)).await;
    let body = r#"{"note": "max_attempts"}"#.to_owned();

    let response = send_raw(&proxy, reqwest::Method::GET, "/v1/realtime", "application/json", body).await;
    let text = response.text().await.expect("response body");

    assert!(!is_policy_refusal(&text), "not refused as a policy: {text}");
}

/// R4-3: a body over the configured limit passes through to a handler that ignores it.
#[tokio::test]
async fn rv_013_an_oversized_body_on_the_cancel_route_still_reaches_the_upstream() {
    let upstream = Upstream::start(Behaviour::Reply(200, "{}")).await;
    let mut config = single(&upstream, 3);
    config.server.body_limit_bytes = 256;
    let proxy = start_proxy(config).await;

    let response = post(
        &proxy,
        "/v1/responses/resp_1/cancel",
        &[],
        &json!({"note": "x".repeat(1024)}),
    )
    .await;
    let status = response.status();
    let text = response.text().await.expect("response body");

    assert_ne!(status, StatusCode::PAYLOAD_TOO_LARGE, "{text}");
    assert!(upstream.count() >= 1, "the cancel reached the upstream: {text}");
}

#[tokio::test]
async fn nc_rv_013_the_same_oversized_body_is_still_413_where_the_handler_reads_it() {
    let upstream = Upstream::start(Behaviour::Reply(200, EMBED_OK)).await;
    let mut config = single(&upstream, 3);
    config.server.body_limit_bytes = 256;
    let proxy = start_proxy(config).await;

    let response = post(
        &proxy,
        "/v1/embeddings",
        &[],
        &json!({"model": "test-model", "input": "x".repeat(1024)}),
    )
    .await;

    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(upstream.count(), 0);
}

/// S-5: a stream that ends cleanly before its final event is reported as an error.
#[tokio::test]
async fn rv_014_a_stream_that_ends_before_its_final_event_ends_with_an_error_event() {
    let upstream = Upstream::start(Behaviour::EndsEarly).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let response = chat(&proxy, &[(MAX, "3")], &chat_body(true)).await;
    let attempts = header(&response, ATTEMPTS);
    let payloads = sse_payloads(&response.text().await.unwrap_or_default());

    assert_eq!(upstream.count(), 1, "an opened stream is never re-sent");
    assert_eq!(attempts.as_deref(), Some("1"));
    let last = payloads.last().expect("the stream must deliver at least one event");
    assert!(
        is_error_payload(last),
        "the stream must end with an error event: {payloads:?}"
    );
}

#[tokio::test]
async fn nc_rv_014_a_finished_stream_without_done_ends_without_an_error_event() {
    let upstream = Upstream::start(Behaviour::FinishedWithoutDone).await;
    let proxy = start_proxy(single(&upstream, 3)).await;

    let response = chat(&proxy, &[(MAX, "3")], &chat_body(true)).await;
    let payloads = sse_payloads(&response.text().await.unwrap_or_default());

    assert!(!payloads.is_empty(), "the stream must deliver events");
    assert!(!payloads.iter().any(is_error_payload), "no error event: {payloads:?}");
}
