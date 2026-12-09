//! Per-request attempt policy for chat completions (GQAdonis/liter-llm#9).
//!
//! A caller can cap how many upstream requests one chat completion makes
//! (`max_attempts`, the initial attempt included) and forbid fallback to another
//! deployment (`allow_fallback: false`). Without a policy nothing here changes a
//! request.
//!
//! Enforcement has three parts that share one [`AttemptLedger`] per request:
//!
//! - [`CountingTransport`] wraps every client's HTTP transport. It counts each real
//!   outbound request carrying the request's internal token, strips the token, and
//!   refuses without I/O once the budget is spent or an earlier attempt may have
//!   reached the upstream.
//! - [`AttemptGate`] wraps every deployment service. It stops fallback when the
//!   policy forbids it, the budget is spent or an attempt was ambiguous, returning a
//!   copy of the real upstream failure without I/O, and otherwise hands the client a
//!   per-call retry budget of what is left.
//! - [`AttemptGuard`] owns the ledger for the handler, writes the receipt headers and
//!   emits one structured record when the request (or its stream) ends.

use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::task::{Context, Poll};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use axum::http::{HeaderMap, HeaderValue};
use bytes::Bytes;
use dashmap::DashMap;
use liter_llm::error::LiterLlmError;
use liter_llm::tower::types::{LlmRequest, LlmResponse};
use liter_llm::{CallOptions, HttpTransport, TransportError, TransportFuture, TransportResponse};
use tower::Service;

use crate::error::ProxyError;

/// Request header carrying the caller's attempt cap.
pub const MAX_ATTEMPTS_HEADER: &str = "x-liter-llm-max-attempts";
/// Request header carrying the caller's fallback switch.
pub const ALLOW_FALLBACK_HEADER: &str = "x-liter-llm-allow-fallback";
/// Response header reporting the number of outbound upstream requests made.
pub const ATTEMPTS_RECEIPT_HEADER: &str = "x-liter-llm-attempts";
/// Response header reporting the policy that was applied.
pub const POLICY_RECEIPT_HEADER: &str = "x-liter-llm-attempt-policy";
/// Body field carrying the caller's attempt cap.
pub const MAX_ATTEMPTS_FIELD: &str = "max_attempts";
/// Body field carrying the caller's fallback switch.
pub const ALLOW_FALLBACK_FIELD: &str = "allow_fallback";

/// Internal header that links an outbound request to its ledger. Added by the
/// proxy as a per-call header and always removed by [`CountingTransport`] before
/// the request leaves the process.
const TOKEN_HEADER: &str = "x-liter-llm-attempt-token";

/// Message of the error a refused attempt produces. [`AttemptGate`] replaces such an
/// error with the real upstream failure, so callers only see it when no upstream
/// failure was recorded.
const REFUSAL_MESSAGE: &str = "attempt policy: no further upstream attempt is allowed for this request";

/// Tracing target of the per-request record.
const RECORD_TARGET: &str = "liter_llm_proxy::attempt_policy";

/// The policy a caller sent, before it is checked against the model's ceiling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestedPolicy {
    /// `None` when the caller only sent `allow_fallback`; the ceiling applies then.
    pub max_attempts: Option<u32>,
    /// `true` unless the caller sent `false`.
    pub allow_fallback: bool,
}

/// The policy applied to one request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttemptPolicy {
    /// Most outbound upstream requests, the initial attempt included.
    pub max_attempts: u32,
    /// Whether a second deployment may be tried.
    pub allow_fallback: bool,
}

impl AttemptPolicy {
    /// The value of [`POLICY_RECEIPT_HEADER`], e.g. `max_attempts=1; allow_fallback=false`.
    #[must_use]
    pub fn describe(&self) -> String {
        format!(
            "max_attempts={}; allow_fallback={}",
            self.max_attempts, self.allow_fallback
        )
    }
}

/// What a model group allows a policy to ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttemptLimits {
    /// `(max_retries + 1) × deployments the routing strategy can try`.
    pub ceiling: u32,
    /// `false` when the group's clients come from a custom client factory, whose
    /// transport the proxy cannot count.
    pub enforceable: bool,
}

impl AttemptLimits {
    /// Limits for a group of `deployments` deployments of which the routing strategy
    /// can try `reachable`, each allowed `max_retries` retries.
    #[must_use]
    pub fn new(max_retries: u32, reachable: usize, enforceable: bool) -> Self {
        let reachable = u32::try_from(reachable.max(1)).unwrap_or(u32::MAX);
        Self {
            ceiling: max_retries.saturating_add(1).saturating_mul(reachable),
            enforceable,
        }
    }

    /// Check `requested` against these limits and resolve it to the applied policy.
    ///
    /// # Errors
    ///
    /// A 400 [`ProxyError`] when the group cannot enforce a policy or the requested
    /// cap exceeds the ceiling.
    pub fn apply(&self, requested: RequestedPolicy, model: &str) -> Result<AttemptPolicy, ProxyError> {
        if !self.enforceable {
            return Err(ProxyError::bad_request(format!(
                "attempt policies are not supported for model '{model}': its clients are built by a custom client factory"
            )));
        }
        let max_attempts = requested.max_attempts.unwrap_or(self.ceiling);
        if max_attempts == 0 {
            return Err(ProxyError::bad_request(format!(
                "{MAX_ATTEMPTS_HEADER} must be at least 1: it counts the initial attempt"
            )));
        }
        if max_attempts > self.ceiling {
            return Err(ProxyError::bad_request(format!(
                "{MAX_ATTEMPTS_HEADER} {max_attempts} exceeds the ceiling of {} attempts for model '{model}'",
                self.ceiling
            )));
        }
        Ok(AttemptPolicy {
            max_attempts,
            allow_fallback: requested.allow_fallback,
        })
    }
}

// ── Parsing ────────────────────────────────────────────────────────────────

/// Read the policy from the request headers and body, removing the body fields so
/// the typed request (which denies unknown fields) never sees them.
///
/// Returns `Ok(None)` when the request carries no policy.
///
/// # Errors
///
/// A 400 [`ProxyError`] when a value is malformed, a header is repeated, or a header
/// and the body give different values.
pub fn parse_requested(
    headers: &HeaderMap,
    body: &mut serde_json::Value,
) -> Result<Option<RequestedPolicy>, ProxyError> {
    let header_max = single_header(headers, MAX_ATTEMPTS_HEADER)?
        .map(|value| parse_max_attempts_text(&value))
        .transpose()?;
    let header_fallback = single_header(headers, ALLOW_FALLBACK_HEADER)?
        .map(|value| parse_allow_fallback_text(&value))
        .transpose()?;

    let (body_max, body_fallback) = match body.as_object_mut() {
        Some(object) => (object.remove(MAX_ATTEMPTS_FIELD), object.remove(ALLOW_FALLBACK_FIELD)),
        None => (None, None),
    };
    let body_max = body_max.map(|value| parse_max_attempts_json(&value)).transpose()?;
    let body_fallback = body_fallback
        .map(|value| parse_allow_fallback_json(&value))
        .transpose()?;

    let max_attempts = agree(header_max, body_max, MAX_ATTEMPTS_FIELD)?;
    let allow_fallback = agree(header_fallback, body_fallback, ALLOW_FALLBACK_FIELD)?;
    if max_attempts.is_none() && allow_fallback.is_none() {
        return Ok(None);
    }
    Ok(Some(RequestedPolicy {
        max_attempts,
        allow_fallback: allow_fallback.unwrap_or(true),
    }))
}

/// Whether a request names an attempt policy in its headers. Used by the entry
/// points that cannot enforce one, to refuse it.
#[must_use]
pub fn headers_request_policy(headers: &HeaderMap) -> bool {
    headers.contains_key(MAX_ATTEMPTS_HEADER) || headers.contains_key(ALLOW_FALLBACK_HEADER)
}

/// Whether a tool call's arguments name an attempt policy. A key counts even when its
/// value is `null`: the caller still asked for a policy the entry point cannot enforce.
#[must_use]
pub fn arguments_request_policy(arguments: Option<&serde_json::Map<String, serde_json::Value>>) -> bool {
    arguments.is_some_and(|arguments| {
        arguments.contains_key(MAX_ATTEMPTS_FIELD) || arguments.contains_key(ALLOW_FALLBACK_FIELD)
    })
}

/// Whether a request body names an attempt policy as a top-level JSON field.
///
/// Keys are compared after JSON decoding, so an escaped spelling of a field name
/// counts. A body the parser rejects (nested past its depth limit, say) fails closed
/// when it looks like a JSON object that could name a policy. Any other body that is
/// not a JSON object names none. The byte scan skips the parse for the common body
/// that holds neither field name nor an escape sequence.
#[must_use]
pub fn body_requests_policy(body: &[u8]) -> bool {
    let mentions = |needle: &[u8]| body.windows(needle.len()).any(|window| window == needle);
    let may_name_one =
        mentions(MAX_ATTEMPTS_FIELD.as_bytes()) || mentions(ALLOW_FALLBACK_FIELD.as_bytes()) || body.contains(&b'\\');
    if !may_name_one {
        return false;
    }
    match serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(body) {
        Ok(object) => arguments_request_policy(Some(&object)),
        // ~keep A route that ignores its body would otherwise run a request whose policy
        // ~keep the parser could not read, so an object-shaped body is refused instead.
        Err(_) => body.iter().find(|byte| !byte.is_ascii_whitespace()) == Some(&b'{'),
    }
}

/// The 400 an entry point that cannot enforce attempt policies returns.
#[must_use]
pub fn unsupported_here(entry_point: &str) -> ProxyError {
    ProxyError::bad_request(format!(
        "attempt policies ({MAX_ATTEMPTS_HEADER}, {ALLOW_FALLBACK_HEADER}) are unsupported on {entry_point}; only chat completions enforce them"
    ))
}

fn single_header(headers: &HeaderMap, name: &str) -> Result<Option<String>, ProxyError> {
    let mut values = headers.get_all(name).iter();
    let Some(first) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(ProxyError::bad_request(format!("{name} must be sent once")));
    }
    first
        .to_str()
        .map(|value| Some(value.trim().to_owned()))
        .map_err(|_| ProxyError::bad_request(format!("{name} must be ASCII text")))
}

fn parse_max_attempts_text(value: &str) -> Result<u32, ProxyError> {
    value
        .parse::<u32>()
        .ok()
        .filter(|n| *n >= 1)
        .ok_or_else(|| ProxyError::bad_request(format!("{MAX_ATTEMPTS_HEADER} must be a positive integer")))
}

fn parse_allow_fallback_text(value: &str) -> Result<bool, ProxyError> {
    match value.to_ascii_lowercase().as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(ProxyError::bad_request(format!(
            "{ALLOW_FALLBACK_HEADER} must be true or false"
        ))),
    }
}

fn parse_max_attempts_json(value: &serde_json::Value) -> Result<u32, ProxyError> {
    value
        .as_u64()
        .filter(|n| *n >= 1)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| ProxyError::bad_request(format!("{MAX_ATTEMPTS_FIELD} must be a positive integer")))
}

fn parse_allow_fallback_json(value: &serde_json::Value) -> Result<bool, ProxyError> {
    value
        .as_bool()
        .ok_or_else(|| ProxyError::bad_request(format!("{ALLOW_FALLBACK_FIELD} must be a boolean")))
}

fn agree<T: PartialEq>(header: Option<T>, body: Option<T>, field: &str) -> Result<Option<T>, ProxyError> {
    match (header, body) {
        (Some(header), Some(body)) if header != body => Err(ProxyError::bad_request(format!(
            "the {field} header and body values differ"
        ))),
        (Some(value), _) | (None, Some(value)) => Ok(Some(value)),
        (None, None) => Ok(None),
    }
}

// ── Ledger ─────────────────────────────────────────────────────────────────

/// Live ledgers, keyed by token. An entry lives as long as its [`AttemptGuard`].
static LEDGERS: LazyLock<DashMap<String, Arc<AttemptLedger>>> = LazyLock::new(DashMap::new);

/// Source of unique tokens within this process.
static TOKEN_COUNTER: AtomicU64 = AtomicU64::new(0);

/// One request's attempt accounting.
#[derive(Debug)]
pub struct AttemptLedger {
    policy: AttemptPolicy,
    state: Mutex<LedgerState>,
}

#[derive(Debug, Default)]
struct LedgerState {
    /// Outbound requests still allowed.
    remaining: u32,
    /// Outbound requests actually started.
    observed: u32,
    /// Deployments the gate has let through.
    deployments_tried: u32,
    /// An attempt may have reached the upstream (a 2xx reply, a failure after
    /// sending, or an attempt abandoned in flight): no further attempt is allowed.
    reached_upstream: bool,
    /// An attempt was abandoned while in flight, which the client reports as a timeout.
    abandoned_in_flight: bool,
    /// A copy of the most recent transient upstream failure.
    last_failure: Option<LiterLlmError>,
}

/// Whether the gate lets a deployment run.
enum Admission {
    Admit { remaining: u32 },
    Refuse,
}

impl AttemptLedger {
    fn new(policy: AttemptPolicy) -> Self {
        Self {
            policy,
            state: Mutex::new(LedgerState {
                remaining: policy.max_attempts,
                ..LedgerState::default()
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, LedgerState> {
        // ~keep A panic while holding the lock leaves plain counters behind; keep using them.
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Outbound requests started so far.
    #[must_use]
    pub fn observed(&self) -> u32 {
        self.lock().observed
    }

    /// Reserve one outbound request. `false` refuses it.
    fn take_attempt(&self) -> bool {
        let mut state = self.lock();
        if state.reached_upstream || state.remaining == 0 {
            return false;
        }
        state.remaining -= 1;
        state.observed += 1;
        true
    }

    fn mark_reached_upstream(&self) {
        self.lock().reached_upstream = true;
    }

    fn mark_abandoned_in_flight(&self) {
        let mut state = self.lock();
        state.reached_upstream = true;
        state.abandoned_in_flight = true;
    }

    fn admit(&self) -> Admission {
        let mut state = self.lock();
        let fallback_forbidden = !self.policy.allow_fallback && state.deployments_tried >= 1;
        if state.reached_upstream || fallback_forbidden || state.remaining == 0 {
            return Admission::Refuse;
        }
        state.deployments_tried += 1;
        Admission::Admit {
            remaining: state.remaining,
        }
    }

    fn record_failure(&self, error: &LiterLlmError) {
        if let Some(copy) = copy_transient(error) {
            self.lock().last_failure = Some(copy);
        }
    }

    /// The error a refused deployment returns: a timeout when an attempt was abandoned
    /// in flight, otherwise the real upstream failure when one was recorded, and
    /// otherwise a network error naming the policy.
    fn refusal_error(&self) -> LiterLlmError {
        let state = self.lock();
        // ~keep An abandoned attempt is always the last one (it marks the upstream as
        // ~keep reached), so it outranks a failure recorded on an earlier deployment.
        if state.abandoned_in_flight {
            return LiterLlmError::Timeout;
        }
        if let Some(copy) = state.last_failure.as_ref().and_then(copy_transient) {
            return copy;
        }
        LiterLlmError::Network {
            message: REFUSAL_MESSAGE.to_owned(),
        }
    }
}

fn lookup(token: &str) -> Option<Arc<AttemptLedger>> {
    LEDGERS.get(token).map(|entry| Arc::clone(entry.value()))
}

fn ledger_of(req: &LlmRequest) -> Option<Arc<AttemptLedger>> {
    req.options()?
        .headers()
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(TOKEN_HEADER))
        .and_then(|(_, token)| lookup(token))
}

/// Copy a transient upstream failure. `LiterLlmError` is not `Clone`; only the
/// variants routing treats as transient are ever recorded, and each is plain data.
fn copy_transient(error: &LiterLlmError) -> Option<LiterLlmError> {
    match error {
        LiterLlmError::RateLimited {
            message,
            retry_after,
            upstream,
        } => Some(LiterLlmError::RateLimited {
            message: message.clone(),
            retry_after: *retry_after,
            upstream: upstream.clone(),
        }),
        LiterLlmError::ServiceUnavailable {
            message,
            status,
            retry_after,
            upstream,
        } => Some(LiterLlmError::ServiceUnavailable {
            message: message.clone(),
            status: *status,
            retry_after: *retry_after,
            upstream: upstream.clone(),
        }),
        LiterLlmError::ServerError {
            message,
            status,
            upstream,
        } => Some(LiterLlmError::ServerError {
            message: message.clone(),
            status: *status,
            upstream: upstream.clone(),
        }),
        LiterLlmError::Timeout => Some(LiterLlmError::Timeout),
        LiterLlmError::Network { message } => Some(LiterLlmError::Network {
            message: message.clone(),
        }),
        _ => None,
    }
}

fn is_refusal(error: &LiterLlmError) -> bool {
    matches!(error, LiterLlmError::Network { message } if message == REFUSAL_MESSAGE)
}

// ── Guard, receipt and record ──────────────────────────────────────────────

const OUTCOME_PENDING: u8 = 0;
const OUTCOME_SUCCESS: u8 = 1;
const OUTCOME_ERROR: u8 = 2;

/// Owns a request's ledger. Dropping it removes the ledger and emits the
/// request's structured record.
#[derive(Debug)]
pub struct AttemptGuard {
    token: String,
    ledger: Arc<AttemptLedger>,
    model: String,
    started: Instant,
    outcome: AtomicU8,
}

impl AttemptGuard {
    /// Register a ledger for one request under `policy`.
    #[must_use]
    pub fn begin(policy: AttemptPolicy, model: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let sequence = TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed);
        let token = format!("{nanos:x}-{sequence:x}");
        let ledger = Arc::new(AttemptLedger::new(policy));
        LEDGERS.insert(token.clone(), Arc::clone(&ledger));
        Self {
            token,
            ledger,
            model: model.to_owned(),
            started: Instant::now(),
            outcome: AtomicU8::new(OUTCOME_PENDING),
        }
    }

    /// The per-call options that link a request to this ledger.
    #[must_use]
    pub fn call_options(&self) -> CallOptions {
        CallOptions::new().with_header(TOKEN_HEADER, self.token.clone())
    }

    /// Record how the request ended.
    pub fn set_outcome(&self, success: bool) {
        let value = if success { OUTCOME_SUCCESS } else { OUTCOME_ERROR };
        self.outcome.store(value, Ordering::Relaxed);
    }

    fn outcome_is_error(&self) -> bool {
        self.outcome.load(Ordering::Relaxed) == OUTCOME_ERROR
    }

    /// Add the receipt headers to `headers`.
    pub fn write_receipt(&self, headers: &mut HeaderMap) {
        write_receipt(headers, &self.ledger.policy, self.ledger.observed());
    }
}

impl Drop for AttemptGuard {
    fn drop(&mut self) {
        LEDGERS.remove(&self.token);
        let outcome = match self.outcome.load(Ordering::Relaxed) {
            OUTCOME_SUCCESS => "success",
            OUTCOME_ERROR => "error",
            _ => "cancelled",
        };
        tracing::info!(
            target: RECORD_TARGET,
            model = %self.model,
            max_attempts = self.ledger.policy.max_attempts,
            allow_fallback = self.ledger.policy.allow_fallback,
            attempts = self.ledger.observed(),
            outcome,
            elapsed_ms = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX),
            "attempt policy request finished"
        );
    }
}

/// Add the receipt headers for `policy` and `attempts` to `headers`.
pub fn write_receipt(headers: &mut HeaderMap, policy: &AttemptPolicy, attempts: u32) {
    headers.insert(ATTEMPTS_RECEIPT_HEADER, HeaderValue::from(attempts));
    if let Ok(value) = HeaderValue::from_str(&policy.describe()) {
        headers.insert(POLICY_RECEIPT_HEADER, value);
    }
}

/// Lets the server request deadline, which answers in place of a cancelled chat
/// handler, still attach the receipt of a policy request.
#[derive(Clone, Debug, Default)]
pub struct ReceiptSlot(Arc<Mutex<Option<Arc<AttemptLedger>>>>);

impl ReceiptSlot {
    /// Link this slot to `guard`'s ledger.
    pub fn fill(&self, guard: &AttemptGuard) {
        *self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Arc::clone(&guard.ledger));
    }

    /// Add the receipt headers when a policy request filled this slot.
    pub fn write_receipt(&self, headers: &mut HeaderMap) {
        let slot = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(ledger) = slot.as_ref() {
            write_receipt(headers, &ledger.policy, ledger.observed());
        }
    }
}

/// A chat stream that holds its request's [`AttemptGuard`] until it ends, and
/// records whether it ended with an error.
pub fn guard_stream<S, T>(
    stream: S,
    guard: AttemptGuard,
) -> impl futures_util::Stream<Item = Result<T, LiterLlmError>> + Send
where
    S: futures_util::Stream<Item = Result<T, LiterLlmError>> + Send,
    T: Send,
{
    use futures_util::StreamExt;

    let guard = Arc::new(guard);
    let on_item = Arc::clone(&guard);
    stream
        .inspect(move |item| {
            if item.is_err() {
                on_item.set_outcome(false);
            }
        })
        .chain(futures_util::stream::poll_fn(move |_| {
            if !guard.outcome_is_error() {
                guard.set_outcome(true);
            }
            Poll::Ready(None)
        }))
}

// ── Counting transport ─────────────────────────────────────────────────────

/// Counts, and bounds, the outbound requests of policy requests.
///
/// A request without the internal token passes through untouched.
pub struct CountingTransport {
    inner: Arc<dyn HttpTransport>,
}

impl CountingTransport {
    /// Wrap `inner`.
    #[must_use]
    pub fn new(inner: Arc<dyn HttpTransport>) -> Self {
        Self { inner }
    }
}

/// Marks the ledger when an outbound request is abandoned before it completes.
struct InFlight {
    ledger: Arc<AttemptLedger>,
    finished: bool,
}

impl Drop for InFlight {
    fn drop(&mut self) {
        if !self.finished {
            self.ledger.mark_abandoned_in_flight();
        }
    }
}

fn refused_attempt() -> TransportError {
    // ~keep "may have reached the server" stops the client's retry loop from sending again.
    TransportError::Failed {
        message: REFUSAL_MESSAGE.to_owned(),
        timed_out: false,
        may_have_reached_server: true,
    }
}

impl HttpTransport for CountingTransport {
    fn execute<'a>(
        &'a self,
        mut request: http::Request<Bytes>,
    ) -> TransportFuture<'a, Result<TransportResponse, TransportError>> {
        let Some(token) = request.headers_mut().remove(TOKEN_HEADER) else {
            return self.inner.execute(request);
        };
        let ledger = token.to_str().ok().and_then(lookup);
        let Some(ledger) = ledger.filter(|ledger| ledger.take_attempt()) else {
            return Box::pin(async { Err(refused_attempt()) });
        };
        let sending = self.inner.execute(request);
        Box::pin(async move {
            let mut in_flight = InFlight {
                ledger: Arc::clone(&ledger),
                finished: false,
            };
            let result = sending.await;
            in_flight.finished = true;
            let reached = match &result {
                Ok(response) => response.status().is_success(),
                // ~keep A transport error cannot tell a refused connection from one dropped
                // ~keep after the request was written, so under a policy every failure is
                // ~keep ambiguous: keep the real error for the caller and send nothing more.
                Err(error) => {
                    ledger.record_failure(&LiterLlmError::from(error.clone()));
                    true
                }
            };
            if reached {
                ledger.mark_reached_upstream();
            }
            result
        })
    }
}

// ── Deployment gate ────────────────────────────────────────────────────────

type BoxedService = tower::util::BoxCloneService<LlmRequest, LlmResponse, LiterLlmError>;

/// Wraps one deployment's service and enforces a policy request's ledger at the
/// deployment boundary.
#[derive(Clone)]
pub struct AttemptGate {
    inner: BoxedService,
    configured_retries: u32,
}

impl AttemptGate {
    /// Wrap `inner`, a deployment whose client retries at most `configured_retries`
    /// times. A policy request never gets more retries than that.
    #[must_use]
    pub fn new(inner: BoxedService, configured_retries: u32) -> Self {
        Self {
            inner,
            configured_retries,
        }
    }
}

/// Retries one admitted deployment may make: what the shared budget still allows after
/// this attempt, capped by the deployment's own retry setting (or a tighter per-call
/// one). The budget only ever narrows operator policy; it never grants extra retries
/// that would keep a request on a failing deployment instead of falling back.
fn deployment_retries(remaining: u32, configured: u32, per_call: Option<u32>) -> u32 {
    remaining
        .saturating_sub(1)
        .min(configured)
        .min(per_call.unwrap_or(configured))
}

impl Service<LlmRequest> for AttemptGate {
    type Response = LlmResponse;
    type Error = LiterLlmError;
    type Future = liter_llm::client::BoxFuture<'static, Result<LlmResponse, LiterLlmError>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), LiterLlmError>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: LlmRequest) -> Self::Future {
        let Some(ledger) = ledger_of(&req) else {
            return Box::pin(self.inner.call(req));
        };
        let remaining = match ledger.admit() {
            Admission::Admit { remaining } => remaining,
            Admission::Refuse => return Box::pin(async move { Err(ledger.refusal_error()) }),
        };
        let options = req.options().cloned().unwrap_or_default();
        let retries = deployment_retries(remaining, self.configured_retries, options.max_retries());
        let options = options.with_max_retries(retries);
        let call = self.inner.call(req.with_options(options));
        Box::pin(async move {
            match call.await {
                Ok(response) => Ok(response),
                Err(error) if is_refusal(&error) => Err(ledger.refusal_error()),
                Err(error) => {
                    ledger.record_failure(&error);
                    Err(error)
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.append(*name, HeaderValue::from_static(value));
        }
        map
    }

    #[test]
    fn a_body_names_a_policy_only_as_a_top_level_json_field() {
        assert!(body_requests_policy(br#"{"max_attempts": 1}"#));
        assert!(body_requests_policy(br#"{"allow_fallback": null}"#));
        assert!(!body_requests_policy(br#"{"input": "max_attempts"}"#));
        assert!(!body_requests_policy(br#"{"metadata": {"max_attempts": 1}}"#));
        assert!(!body_requests_policy(b""));
        assert!(!body_requests_policy(b"max_attempts=1"));
        let escaped_key = ["{\"max", "\\", "u005fattempts\": 1}"].concat();
        assert!(
            body_requests_policy(escaped_key.as_bytes()),
            "an escaped key is still the key"
        );
        let escaped_value = ["{\"note\": \"a", "\\", "u0062\"}"].concat();
        assert!(
            !body_requests_policy(escaped_value.as_bytes()),
            "an escape alone names nothing"
        );
        let too_deep = format!("{{\"max_attempts\": 1, \"x\": {}{}}}", "[".repeat(200), "]".repeat(200));
        assert!(
            body_requests_policy(too_deep.as_bytes()),
            "an unparseable object fails closed"
        );
        let deep_without_policy = format!("{{\"x\": {}{}}}", "[".repeat(200), "]".repeat(200));
        assert!(!body_requests_policy(deep_without_policy.as_bytes()));
    }

    #[test]
    fn a_deployment_never_gets_more_retries_than_it_is_configured_for() {
        assert_eq!(deployment_retries(2, 0, None), 0);
        assert_eq!(deployment_retries(5, 2, None), 2);
        assert_eq!(deployment_retries(2, 3, None), 1);
        assert_eq!(deployment_retries(5, 3, Some(1)), 1);
        assert_eq!(deployment_retries(1, 3, None), 0);
        assert_eq!(
            deployment_retries(5, 0, Some(3)),
            0,
            "a looser per-call setting never widens it"
        );
        assert_eq!(deployment_retries(5, 1, Some(4)), 1);
    }

    #[test]
    fn an_attempt_abandoned_in_flight_outranks_an_earlier_upstream_failure() {
        let ledger = AttemptLedger::new(AttemptPolicy {
            max_attempts: 2,
            allow_fallback: true,
        });
        ledger.record_failure(&LiterLlmError::ServiceUnavailable {
            message: "synthetic overload".to_owned(),
            status: 503,
            retry_after: None,
            upstream: None,
        });
        ledger.mark_abandoned_in_flight();
        assert!(matches!(ledger.refusal_error(), LiterLlmError::Timeout));
    }

    #[test]
    fn without_an_abandoned_attempt_the_recorded_upstream_failure_is_returned() {
        let ledger = AttemptLedger::new(AttemptPolicy {
            max_attempts: 2,
            allow_fallback: true,
        });
        ledger.record_failure(&LiterLlmError::ServiceUnavailable {
            message: "synthetic overload".to_owned(),
            status: 503,
            retry_after: None,
            upstream: None,
        });
        assert!(matches!(
            ledger.refusal_error(),
            LiterLlmError::ServiceUnavailable { status: 503, .. }
        ));
    }

    #[test]
    fn a_request_without_a_policy_parses_to_none_and_keeps_its_body() {
        let mut body = serde_json::json!({"model": "m", "messages": []});
        let parsed = parse_requested(&HeaderMap::new(), &mut body).expect("no policy is valid");
        assert_eq!(parsed, None);
        assert_eq!(body, serde_json::json!({"model": "m", "messages": []}));
    }

    #[test]
    fn body_fields_are_removed_and_agree_with_headers() {
        let mut body = serde_json::json!({"model": "m", "max_attempts": 1, "allow_fallback": false});
        let parsed = parse_requested(&headers(&[(MAX_ATTEMPTS_HEADER, "1")]), &mut body).expect("valid");
        assert_eq!(
            parsed,
            Some(RequestedPolicy {
                max_attempts: Some(1),
                allow_fallback: false
            })
        );
        assert_eq!(body, serde_json::json!({"model": "m"}));
    }

    #[test]
    fn malformed_and_conflicting_values_are_refused() {
        for value in ["0", "abc", "-1", "1.5"] {
            let mut body = serde_json::json!({});
            let mut map = HeaderMap::new();
            map.insert(MAX_ATTEMPTS_HEADER, HeaderValue::from_static(value));
            assert!(parse_requested(&map, &mut body).is_err(), "{value} must be refused");
        }
        let mut body = serde_json::json!({"max_attempts": 2});
        assert!(parse_requested(&headers(&[(MAX_ATTEMPTS_HEADER, "1")]), &mut body).is_err());
        let mut body = serde_json::json!({});
        assert!(parse_requested(&headers(&[(ALLOW_FALLBACK_HEADER, "yes")]), &mut body).is_err());
    }

    #[test]
    fn the_ceiling_is_retries_plus_one_times_reachable_deployments() {
        let limits = AttemptLimits::new(3, 2, true);
        assert_eq!(limits.ceiling, 8);
        let requested = RequestedPolicy {
            max_attempts: Some(9),
            allow_fallback: true,
        };
        assert!(limits.apply(requested, "m").is_err());
    }

    #[test]
    fn a_zero_attempt_cap_is_refused() {
        let limits = AttemptLimits::new(3, 1, true);
        let requested = RequestedPolicy {
            max_attempts: Some(0),
            allow_fallback: true,
        };
        assert!(limits.apply(requested, "m").is_err());
    }
}
