use std::io;

use aws_sdk_s3::primitives::ByteStream;
use bytes::{Bytes, BytesMut};
use futures_util::{Stream, StreamExt};

use crate::{observability::metrics::Operation, state::AppState};
use tracing::Instrument;

/// Stream to the client while accumulating an unrestricted RAM-only cache copy.
/// Only a complete response is uploaded. No disk files or object-size cap.
pub fn cache_stream<S>(
    upstream: S,
    expected_length: Option<u64>,
    state: AppState,
    key: String,
    content_type: Option<String>,
    mut operation: Operation,
    parent: opentelemetry::Context,
) -> impl Stream<Item = io::Result<Bytes>> + Send
where
    S: Stream<Item = Result<Bytes, reqwest::Error>> + Send + 'static,
{
    async_stream::try_stream! {
        let mut upstream = Box::pin(upstream);
        let mut cache = BytesMut::new();
        let mut received = 0_u64;
        while let Some(chunk) = upstream.next().instrument(operation.span.clone()).await {
            // Errors terminate the HTTP body and drop the incomplete cache copy.
            let chunk = chunk.map_err(|error| { operation.result("error"); io::Error::other(error.without_url()) })?;
            received += chunk.len() as u64;
            cache.extend_from_slice(&chunk);
            yield chunk;
        }
        if expected_length.is_some_and(|length| length != received) {
            operation.result("error");
            Err(io::Error::new(io::ErrorKind::UnexpectedEof, "Incomplete upstream image"))?;
        }
        operation.result("success");
        drop(operation);
        // freeze transfers ownership without copying the completed image.
        let completed = cache.freeze();
        let mut upload = state.metrics.upload(parent);
        let span = upload.span.clone();
        let cancellation = state.stop_uploads.clone();
        state.uploads.spawn(async move {
            let request = state.config.s3_config.client.put_object()
                .bucket(&state.config.s3_config.bucket_name)
                .key(&key)
                .content_length(received as i64)
                .body(ByteStream::from(completed))
                .set_content_type(content_type);
            tokio::select! {
                _ = cancellation.cancelled() => {}
                result = request.send() => match result {
                    Ok(_) => { upload.result("success"); tracing::info!(request_hash = %key, "Cached image"); }
                    Err(error) => { upload.result("error"); tracing::warn!(%error, request_hash = %key, "Cache upload failed"); }
                }
            }
        }.instrument(span));
    }
}
