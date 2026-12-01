use crate::state::AppState;
use axum::{
    body::Body,
    extract::{MatchedPath, State},
    http::{HeaderMap, Request},
    middleware::Next,
    response::Response,
};
use opentelemetry::{global, propagation::Extractor};
use tracing::Instrument;
use tracing_opentelemetry::OpenTelemetrySpanExt;

struct Headers<'a>(&'a HeaderMap);
impl Extractor for Headers<'_> {
    fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).and_then(|value| value.to_str().ok())
    }
    fn keys(&self) -> Vec<&str> {
        self.0.keys().map(|key| key.as_str()).collect()
    }
}

pub async fn attach_request_context(
    State(state): State<AppState>,
    request: Request<Body>,
    next: Next,
) -> Response {
    let method = match request.method().as_str() {
        "GET" => "GET",
        "HEAD" => "HEAD",
        "POST" => "POST",
        "PUT" => "PUT",
        "PATCH" => "PATCH",
        "DELETE" => "DELETE",
        "OPTIONS" => "OPTIONS",
        _ => "OTHER",
    };
    let route = match request
        .extensions()
        .get::<MatchedPath>()
        .map(MatchedPath::as_str)
    {
        Some("/unsafe/{*wildcard}") => "/unsafe/{*wildcard}",
        Some("/healthz") => "/healthz",
        _ => "unmatched",
    };
    let span = tracing::info_span!("http.request", otel.kind = "server");
    span.set_attribute("http.request.method", method);
    span.set_attribute("http.route", route);
    let parent = global::get_text_map_propagator(|p| p.extract(&Headers(request.headers())));
    let _ = span.set_parent(parent);
    let mut request_metrics = state.metrics.request(method, route, span.clone());
    let response = next.run(request).instrument(span).await;
    request_metrics.status = response.status().as_u16();
    let (parts, body) = response.into_parts();
    Response::from_parts(parts, request_metrics.body(body))
}
