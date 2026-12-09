use axum::Extension;
use axum::Json;
use axum::extract::State;
use axum::http::HeaderMap;
use std::time::Instant;

use axum::response::{IntoResponse, Response};
use futures_util::StreamExt;
use futures_util::stream::BoxStream;
use liter_llm::error::LiterLlmError;
use tower::Service;

use liter_llm::tower::types::{LlmRequest, LlmResponse};
use liter_llm::types::{ChatCompletionChunk, ChatCompletionRequest};

use crate::attempt_policy::{self, AttemptGuard, ReceiptSlot};
use crate::auth::KeyContext;
use crate::error::ProxyError;
use crate::state::AppState;
use crate::streaming;

/// POST /v1/chat/completions
///
/// Accepts an OpenAI-compatible chat completion request, checks model access
/// for the authenticated key, and dispatches to the appropriate Tower service.
/// When `"stream": true` is present in the request body the response is
/// returned as an SSE stream; otherwise a single JSON body is returned.
#[utoipa::path(
    post,
    path = "/v1/chat/completions",
    tag = "chat",
    request_body(content_type = "application/json", description = "Chat completion request"),
    responses(
        (status = 200, description = "Chat completion response"),
        (status = 400, description = "Bad request", body = crate::openapi::ProxyErrorBody),
        (status = 404, description = "Model not found", body = crate::openapi::ProxyErrorBody),
        (status = 422, description = "Unprocessable entity", body = crate::openapi::ProxyErrorBody),
        (status = 401, description = "Unauthorized", body = crate::openapi::ProxyErrorBody),
        (status = 429, description = "Rate limited", body = crate::openapi::ProxyErrorBody),
        (status = 500, description = "Internal server error", body = crate::openapi::ProxyErrorBody),
        (status = 415, description = "Unsupported media type", body = crate::openapi::ProxyErrorBody),
        (status = 503, description = "Service unavailable", body = crate::openapi::ProxyErrorBody),
    ),
    security(("bearer_auth" = [])),
)]
pub async fn chat_completions(
    State(state): State<AppState>,
    Extension(key_ctx): Extension<KeyContext>,
    headers: HeaderMap,
    receipt: Option<Extension<ReceiptSlot>>,
    Json(mut body): Json<serde_json::Value>,
) -> Result<Response, ProxyError> {
    // ~keep Read (and remove) the attempt policy before anything else reads the body, so the
    // ~keep typed request, which denies unknown fields, never sees its body fields.
    let requested = attempt_policy::parse_requested(&headers, &mut body)?;

    // ~keep Read `stream` and `model` from raw JSON because the typed `stream` field is pub(crate).
    let is_stream = body.get("stream").and_then(serde_json::Value::as_bool).unwrap_or(false);

    let model = body
        .get("model")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| ProxyError::bad_request("missing 'model' field"))?
        .to_owned();

    if !key_ctx.can_access_model(&model) {
        return Err(ProxyError::forbidden(format!(
            "key '{}' is not allowed to access model '{model}'",
            key_ctx.redacted_id()
        )));
    }

    // ~keep Checked against the group's ceiling before any upstream request; a request
    // ~keep without a policy takes exactly the path it took before policies existed.
    // ~keep The guard exists before the body is validated, so every failure after this
    // ~keep point, including a malformed body, still carries the receipt and the record.
    let guard = match requested {
        Some(requested) => {
            let policy = state.service_pool.attempt_limits(&model)?.apply(requested, &model)?;
            Some(AttemptGuard::begin(policy, &model))
        }
        None => None,
    };
    if let (Some(guard), Some(Extension(slot))) = (&guard, &receipt) {
        slot.fill(guard);
    }

    let mut req: ChatCompletionRequest = match serde_json::from_value(body) {
        Ok(req) => req,
        Err(e) => return fail(ProxyError::bad_request(e.to_string()), guard),
    };

    let llm_req = if is_stream {
        request_stream_usage(&mut req);
        LlmRequest::ChatStream(req)
    } else {
        LlmRequest::Chat(req)
    };
    let llm_req = llm_req.with_context(key_ctx.tenant_context());

    let mut svc = match state.service_pool.get_service(&model) {
        Ok(svc) => svc,
        Err(err) => return fail(err, guard),
    };

    let llm_req = match &guard {
        Some(guard) => llm_req.with_options(guard.call_options()),
        None => llm_req,
    };

    let started = Instant::now();
    let result = svc.call(llm_req).await.inspect_err(|err| {
        log_upstream_failure(&model, is_stream, started, err, "before response");
    });

    match guard {
        None => respond(result?, model, started),
        Some(guard) => Ok(respond_with_receipt(result, model, started, guard)),
    }
}

/// Fail before any upstream request: with a policy the error carries the receipt.
fn fail(err: ProxyError, guard: Option<AttemptGuard>) -> Result<Response, ProxyError> {
    match guard {
        Some(guard) => Ok(error_with_receipt(err, &guard)),
        None => Err(err),
    }
}

/// An error response for a policy request: outcome recorded, receipt headers attached.
fn error_with_receipt(err: ProxyError, guard: &AttemptGuard) -> Response {
    guard.set_outcome(false);
    let mut receipt = HeaderMap::new();
    guard.write_receipt(&mut receipt);
    let mut response = err.into_response();
    response.headers_mut().extend(receipt);
    response
}

/// Turn a chat service response into the HTTP response.
fn respond(resp: LlmResponse, model: String, started: Instant) -> Result<Response, ProxyError> {
    match resp {
        LlmResponse::ChatStream(stream) => Ok(streaming::sse_response(Box::pin(log_stream_failures(
            stream, model, started,
        )))),
        LlmResponse::Chat(completion) => Ok(Json(completion).into_response()),
        other => Err(ProxyError::internal(format!("unexpected response variant: {other:?}"))),
    }
}

/// [`respond`] for a request with an attempt policy: success, error and stream
/// responses all carry the receipt headers, and the guard lives until the response
/// (or its stream) is finished.
fn respond_with_receipt(
    result: Result<LlmResponse, LiterLlmError>,
    model: String,
    started: Instant,
    guard: AttemptGuard,
) -> Response {
    let mut receipt = HeaderMap::new();
    let mut response = match result {
        Ok(LlmResponse::ChatStream(stream)) => {
            // ~keep Retries finish before the first byte, so the count is final here.
            guard.write_receipt(&mut receipt);
            let stream = attempt_policy::guard_stream(log_stream_failures(stream, model, started), guard);
            streaming::sse_response(Box::pin(stream))
        }
        Ok(LlmResponse::Chat(completion)) => {
            guard.set_outcome(true);
            guard.write_receipt(&mut receipt);
            Json(completion).into_response()
        }
        Ok(other) => {
            return error_with_receipt(
                ProxyError::internal(format!("unexpected response variant: {other:?}")),
                &guard,
            );
        }
        Err(err) => return error_with_receipt(ProxyError::from(err), &guard),
    };
    response.headers_mut().extend(receipt);
    response
}

/// Log mid-stream failures with the model alias.
fn log_stream_failures(
    stream: BoxStream<'static, Result<ChatCompletionChunk, LiterLlmError>>,
    model: String,
    started: Instant,
) -> impl futures_util::Stream<Item = Result<ChatCompletionChunk, LiterLlmError>> + Send + 'static {
    // ~keep Mid-stream failures reach the client as an SSE error event only;
    // ~keep log them here too so operators can attribute them to a model.
    stream.inspect(move |item| {
        if let Err(err) = item {
            log_upstream_failure(&model, true, started, err, "mid-stream");
        }
    })
}

/// Log a failed upstream chat call with the model alias and elapsed time.
///
/// The `tower_http` trace layer only records status and latency, so a stream of
/// identical 500s cannot be traced to a provider without this line.
fn log_upstream_failure(model: &str, stream: bool, started: Instant, err: &LiterLlmError, phase: &str) {
    let message: String = err.to_string().chars().take(300).collect();
    tracing::warn!(
        model,
        stream,
        phase,
        elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        upstream_status = err.status_code(),
        error_type = err.error_type(),
        message = %message,
        "upstream chat request failed"
    );
}

/// Make a proxy-originated streaming request ask the upstream for its final
/// usage chunk.
///
/// ~keep The client already requests usage for OpenAI, Azure and custom
/// ~keep endpoints by default (issue #266), but it preserves an explicit caller
/// ~keep override. The proxy enforces per-key `tpm`, so it must see usage even
/// ~keep when the caller disabled it: without a usage chunk the limit cannot
/// ~keep count a streamed response (issue #523). Providers that do not support
/// ~keep `stream_options` strip it in their request transform.
fn request_stream_usage(req: &mut ChatCompletionRequest) {
    req.stream_options.get_or_insert_default().include_usage = Some(true);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat_request(body: serde_json::Value) -> ChatCompletionRequest {
        serde_json::from_value(body).expect("request body must deserialize")
    }

    #[test]
    fn streaming_request_adds_usage_when_the_caller_sent_no_options() {
        let mut req = chat_request(serde_json::json!({"model": "gpt-4o", "messages": [], "stream": true}));

        request_stream_usage(&mut req);

        assert_eq!(
            req.stream_options.and_then(|options| options.include_usage),
            Some(true),
            "a proxy-originated stream must request usage so per-key tpm can count it"
        );
    }

    #[test]
    fn streaming_request_overrides_a_caller_that_disabled_usage() {
        let mut req = chat_request(serde_json::json!({
            "model": "gpt-4o",
            "messages": [],
            "stream": true,
            "stream_options": {"include_usage": false},
        }));

        request_stream_usage(&mut req);

        assert_eq!(
            req.stream_options.and_then(|options| options.include_usage),
            Some(true),
            "the proxy's token accounting cannot be disabled by the caller"
        );
    }
}
