use crate::{error::AppError, state::AppState};
use axum::body::Body;
use axum::extract::{OriginalUri, State};
use axum::http::header::HeaderMap;
use axum::response::Response;
use http::StatusCode;
use reqwest::Client;
use sha2::{Digest, Sha256};
use std::sync::LazyLock;
use tracing::Instrument;
use tracing_opentelemetry::OpenTelemetrySpanExt;

static CLIENT: LazyLock<Client> = LazyLock::new(|| {
    Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .expect("Failed to create HTTP client")
});

pub fn get_request_hash(path: &str, accept_header: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(path.as_bytes());
    hasher.update(accept_header.as_bytes());

    let result = hasher.finalize();
    hex::encode(result)
}

pub async fn unsafe_image(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let path = uri.path().to_owned();
    let accept_header = headers
        .get("Accept")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");

    let request_hash = get_request_hash(&path, accept_header);

    let mut lookup = state.metrics.lookup();
    let s3_result = state
        .config
        .s3_config
        .client
        .get_object()
        .bucket(state.config.s3_config.bucket_name.clone())
        .key(&request_hash)
        .send()
        .instrument(lookup.span.clone())
        .await;

    lookup.result(match &s3_result {
        Ok(_) => "hit",
        Err(e) if e.as_service_error().is_some_and(|e| e.is_no_such_key()) => "miss",
        Err(_) => "error",
    });
    drop(lookup);
    match s3_result {
        Ok(s3_result) => {
            tracing::info!(
                request_hash = %request_hash,
                "Cache hit for key"
            );

            let mut response_builder = image_response(StatusCode::OK);
            if let Some(content_type) = s3_result.content_type {
                response_builder = response_builder.header("Content-Type", content_type);
            }
            let response = response_builder
                .body(Body::from_stream(tokio_util::io::ReaderStream::new(
                    s3_result.body.into_async_read(),
                )))
                .map_err(|e| {
                    tracing::error!(
                        error = ?e,
                        request_hash = %request_hash,
                        "Failed to build response from S3 response"
                    );
                    AppError::UpstreamError(StatusCode::INTERNAL_SERVER_ERROR)
                })?;

            return Ok(response);
        }
        Err(e) => {
            if e.as_service_error().is_some_and(|e| e.is_no_such_key()) {
                tracing::info!(request_hash = %request_hash, "Cache miss for key");
            } else {
                tracing::warn!(error = ?e, request_hash = %request_hash, "Cache read failed; bypassing cache");
            }
        }
    };

    let parent = tracing::Span::current().context();
    let mut upstream = state.metrics.upstream();
    let propagation_headers = crate::observability::propagation_headers(&upstream.span.context());
    let resp = CLIENT
        .get(crate::config::upstream_url(
            &state.config.imgproxy_url,
            &path,
        ))
        .headers(propagation_headers)
        .header("Accept", accept_header)
        .send()
        .instrument(upstream.span.clone())
        .await
        .map_err(|e| {
            upstream.result("error");
            let e = e.without_url();
            tracing::error!(
                error = ?e,
                request_hash = %request_hash,
                "Failed to fetch image from imgproxy"
            );
            AppError::UpstreamError(StatusCode::INTERNAL_SERVER_ERROR)
        })?
        .error_for_status()
        .map_err(|e| {
            upstream.result("error");
            let e = e.without_url();
            tracing::error!(
                error = ?e,
                request_hash = %request_hash,
                "Received error status from imgproxy"
            );
            AppError::UpstreamError(e.status().unwrap_or(StatusCode::INTERNAL_SERVER_ERROR))
        })?;
    let headers = resp.headers().clone();
    let content_type = headers.get("Content-Type");
    let s3_content_type = content_type
        .and_then(|h| h.to_str().ok())
        .map(str::to_owned);
    let status = resp.status();
    let body = crate::cache::cache_stream(
        resp.bytes_stream(),
        headers
            .get("Content-Length")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse().ok()),
        state.clone(),
        request_hash.clone(),
        s3_content_type,
        upstream,
        parent,
    );

    let mut response_builder = image_response(status);
    if let Some(content_type) = content_type {
        response_builder
            .headers_mut()
            .unwrap()
            .insert("Content-Type", content_type.clone());
    }

    let response = response_builder
        .body(Body::from_stream(body))
        .map_err(|e| {
            tracing::error!(
                error = ?e,
                request_hash = %request_hash,
                "Failed to build response from imgproxy response"
            );
            AppError::UpstreamError(StatusCode::INTERNAL_SERVER_ERROR)
        })?;

    Ok(response)
}

fn image_response(status: StatusCode) -> http::response::Builder {
    Response::builder()
        .status(status)
        .header("Vary", "Accept")
        .header("Cache-Control", "public, max-age=31536000, immutable")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cache_key_matches_node_path_and_raw_accept() {
        assert_eq!(
            get_request_hash("/unsafe/example", "image/jpeg"),
            "d75f37f9bd2d2fea339998dec643f2e2f42839b11b14135d4986e0ac814f32fe"
        );
        assert_ne!(
            get_request_hash("/unsafe/example", "image/jpeg"),
            get_request_hash("/unsafe/example", "image/avif")
        );
    }

    #[test]
    fn image_headers_cover_hits_and_misses() {
        let response = image_response(StatusCode::OK).body(Body::empty()).unwrap();
        assert_eq!(response.headers()["vary"], "Accept");
        assert_eq!(
            response.headers()["cache-control"],
            "public, max-age=31536000, immutable"
        );
    }
}
