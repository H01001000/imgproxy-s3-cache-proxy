use axum::body::Body;
use bytes::Bytes;
use http_body::{Body as HttpBody, Frame, SizeHint};
use opentelemetry::{
    KeyValue, global,
    metrics::{Counter, Histogram, UpDownCounter},
};
use std::{
    pin::Pin,
    task::{Context, Poll},
    time::Instant,
};
use tracing::Span;
use tracing_opentelemetry::OpenTelemetrySpanExt;

const DURATION_BOUNDS: &[f64] = &[
    0.001, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0,
];

#[derive(Clone, Debug)]
pub struct Metrics {
    requests: Counter<u64>,
    request_duration: Histogram<f64>,
    response_bytes: Counter<u64>,
    requests_active: UpDownCounter<i64>,
    lookup: Instruments,
    upstream: Instruments,
    upload: Instruments,
}
#[derive(Clone, Debug)]
struct Instruments {
    count: Counter<u64>,
    duration: Histogram<f64>,
    active: UpDownCounter<i64>,
}
impl Instruments {
    fn new(meter: &opentelemetry::metrics::Meter, name: &str) -> Self {
        Self {
            count: meter
                .u64_counter(name.to_owned())
                .with_unit("{operation}")
                .build(),
            duration: meter
                .f64_histogram(format!("{name}.duration"))
                .with_unit("s")
                .with_boundaries(DURATION_BOUNDS.to_vec())
                .build(),
            active: meter
                .i64_up_down_counter(format!("{name}.active"))
                .with_unit("{operation}")
                .build(),
        }
    }
}
impl Default for Metrics {
    fn default() -> Self {
        Self::new()
    }
}
impl Metrics {
    pub fn new() -> Self {
        let meter = global::meter("imgproxy-s3-cache-proxy");
        Self {
            requests: meter
                .u64_counter("image.proxy.requests")
                .with_unit("{request}")
                .build(),
            request_duration: meter
                .f64_histogram("image.proxy.request.duration")
                .with_unit("s")
                .with_boundaries(DURATION_BOUNDS.to_vec())
                .build(),
            response_bytes: meter
                .u64_counter("image.proxy.response.bytes")
                .with_unit("By")
                .build(),
            requests_active: meter
                .i64_up_down_counter("image.proxy.requests.active")
                .with_unit("{request}")
                .build(),
            lookup: Instruments::new(&meter, "image.cache.lookups"),
            upstream: Instruments::new(&meter, "image.upstream.requests"),
            upload: Instruments::new(&meter, "image.cache.uploads"),
        }
    }
    pub fn lookup(&self) -> Operation {
        Operation::new(
            self.lookup.clone(),
            tracing::info_span!("cache.lookup", otel.kind = "client"),
        )
    }
    pub fn upstream(&self) -> Operation {
        Operation::new(
            self.upstream.clone(),
            tracing::info_span!("upstream.fetch", otel.kind = "client"),
        )
    }
    pub fn upload(&self, parent: opentelemetry::Context) -> Operation {
        let span = tracing::info_span!(parent: None, "cache.upload", otel.kind="client");
        let _ = span.set_parent(parent);
        Operation::new(self.upload.clone(), span)
    }
    pub fn request(&self, method: &'static str, route: &'static str, span: Span) -> RequestGuard {
        let attributes = vec![
            KeyValue::new("http.request.method", method),
            KeyValue::new("http.route", route),
        ];
        self.requests_active.add(1, &attributes);
        RequestGuard {
            metrics: self.clone(),
            started: Instant::now(),
            attributes,
            span,
            status: 0,
            finished: false,
        }
    }
}
pub struct Operation {
    instruments: Instruments,
    started: Instant,
    pub span: Span,
    result: &'static str,
}
impl Operation {
    fn new(instruments: Instruments, span: Span) -> Self {
        instruments.active.add(1, &[]);
        Self {
            instruments,
            started: Instant::now(),
            span,
            result: "cancelled",
        }
    }
    pub fn result(&mut self, result: &'static str) {
        self.result = result;
    }
}
impl Drop for Operation {
    fn drop(&mut self) {
        let _context = self.span.context().attach();
        let attributes = [KeyValue::new("result", self.result)];
        self.instruments.count.add(1, &attributes);
        self.instruments
            .duration
            .record(self.started.elapsed().as_secs_f64(), &attributes);
        self.instruments.active.add(-1, &[]);
        self.span.set_attribute("result", self.result);
        if self.result == "error" {
            self.span
                .set_status(opentelemetry::trace::Status::error("operation failed"));
        }
    }
}

pub struct RequestGuard {
    metrics: Metrics,
    started: Instant,
    attributes: Vec<KeyValue>,
    pub span: Span,
    pub status: u16,
    finished: bool,
}
impl RequestGuard {
    fn finish(&mut self, result: &'static str) {
        if self.finished {
            return;
        }
        self.finished = true;
        let _context = self.span.context().attach();
        self.metrics.requests_active.add(-1, &self.attributes);
        let mut attributes = self.attributes.clone();
        attributes.push(KeyValue::new(
            "http.response.status_code",
            i64::from(self.status),
        ));
        attributes.push(KeyValue::new("result", result));
        self.metrics.requests.add(1, &attributes);
        self.metrics
            .request_duration
            .record(self.started.elapsed().as_secs_f64(), &attributes);
        self.span
            .set_attribute("http.response.status_code", i64::from(self.status));
        self.span.set_attribute("result", result);
        if result == "error" {
            self.span
                .set_status(opentelemetry::trace::Status::error("request failed"));
        }
    }
    pub fn body(self, inner: Body) -> Body {
        Body::new(ObservedBody {
            inner,
            request: self,
        })
    }
}
impl Drop for RequestGuard {
    fn drop(&mut self) {
        self.finish("cancelled");
    }
}
struct ObservedBody {
    inner: Body,
    request: RequestGuard,
}
impl HttpBody for ObservedBody {
    type Data = Bytes;
    type Error = axum::Error;
    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, axum::Error>>> {
        let span = self.request.span.clone();
        let _entered = span.enter();
        let result = Pin::new(&mut self.inner).poll_frame(cx);
        match &result {
            Poll::Ready(Some(Ok(frame))) => {
                if let Some(data) = frame.data_ref() {
                    self.request
                        .metrics
                        .response_bytes
                        .add(data.len() as u64, &self.request.attributes);
                }
                if self.inner.is_end_stream() {
                    let result = if self.request.status >= 500 {
                        "error"
                    } else {
                        "success"
                    };
                    self.request.finish(result);
                }
            }
            Poll::Ready(Some(Err(_))) => {
                self.request.finish("error");
                tracing::error!("Response body failed");
            }
            Poll::Ready(None) => {
                let result = if self.request.status >= 500 {
                    "error"
                } else {
                    "success"
                };
                self.request.finish(result);
            }
            Poll::Pending => {}
        }
        result
    }
    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }
    fn size_hint(&self) -> SizeHint {
        self.inner.size_hint()
    }
}
impl Drop for ObservedBody {
    fn drop(&mut self) {
        // Empty responses and HEAD may never be polled by the HTTP server.
        if self.inner.is_end_stream() {
            let result = if self.request.status >= 500 {
                "error"
            } else {
                "success"
            };
            self.request.finish(result);
        }
    }
}
