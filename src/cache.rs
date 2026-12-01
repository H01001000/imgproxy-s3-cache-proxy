use std::io;

use aws_sdk_s3::primitives::ByteStream;
use bytes::{Bytes, BytesMut};
use futures_util::{Stream, StreamExt};

use crate::config::S3Config;

/// Stream to the client while accumulating an unrestricted RAM-only cache copy.
/// Only a complete response is uploaded. No disk files or object-size cap.
pub fn cache_stream<S>(
    upstream: S,
    expected_length: Option<u64>,
    storage: S3Config,
    key: String,
    content_type: Option<String>,
) -> impl Stream<Item = io::Result<Bytes>> + Send
where
    S: Stream<Item = Result<Bytes, reqwest::Error>> + Send + 'static,
{
    async_stream::try_stream! {
        let mut upstream = Box::pin(upstream);
        let mut cache = BytesMut::new();
        let mut received = 0_u64;
        while let Some(chunk) = upstream.next().await {
            // Errors terminate the HTTP body and drop the incomplete cache copy.
            let chunk = chunk.map_err(io::Error::other)?;
            received += chunk.len() as u64;
            cache.extend_from_slice(&chunk);
            yield chunk;
        }
        if expected_length.is_some_and(|length| length != received) {
            Err(io::Error::new(io::ErrorKind::UnexpectedEof, "Incomplete upstream image"))?;
        }
        // freeze transfers ownership without copying the completed image.
        let completed = cache.freeze();
        tokio::spawn(async move {
            let result = storage.client.put_object()
                .bucket(&storage.bucket_name)
                .key(&key)
                .content_length(received as i64)
                .body(ByteStream::from(completed))
                .set_content_type(content_type)
                .send().await;
            match result {
                Ok(_) => tracing::info!(request_hash = %key, "Cached image"),
                Err(error) => tracing::warn!(%error, request_hash = %key, "Cache upload failed"),
            }
        });
    }
}
