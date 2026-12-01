use axum::{
    Router,
    body::{Body, Bytes},
    extract::{Request, State},
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::post,
};
use opentelemetry_proto::tonic::collector::{
    logs::v1::{
        ExportLogsServiceRequest, ExportLogsServiceResponse,
        logs_service_server::{LogsService, LogsServiceServer},
    },
    metrics::v1::{
        ExportMetricsServiceRequest, ExportMetricsServiceResponse,
        metrics_service_server::{MetricsService, MetricsServiceServer},
    },
    trace::v1::{
        ExportTraceServiceRequest, ExportTraceServiceResponse,
        trace_service_server::{TraceService, TraceServiceServer},
    },
};
use opentelemetry_proto::tonic::{
    common::v1::any_value::Value,
    metrics::v1::{metric::Data, number_data_point::Value as Number},
};
use prost::Message;
use std::{
    collections::HashMap,
    fs::{self, File},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::net::TcpListener;
use tokio_stream::wrappers::TcpListenerStream;

#[derive(Default)]
struct CapturedData {
    traces: Vec<ExportTraceServiceRequest>,
    metrics: Vec<ExportMetricsServiceRequest>,
    logs: Vec<ExportLogsServiceRequest>,
    headers: Vec<HeaderMap>,
    objects: HashMap<String, Vec<u8>>,
    upstream_headers: Vec<HeaderMap>,
}
#[derive(Clone, Default)]
struct Capture(Arc<Mutex<CapturedData>>);
#[tonic::async_trait]
impl TraceService for Capture {
    async fn export(
        &self,
        req: tonic::Request<ExportTraceServiceRequest>,
    ) -> Result<tonic::Response<ExportTraceServiceResponse>, tonic::Status> {
        self.0.lock().unwrap().traces.push(req.into_inner());
        Ok(tonic::Response::new(Default::default()))
    }
}
#[tonic::async_trait]
impl MetricsService for Capture {
    async fn export(
        &self,
        req: tonic::Request<ExportMetricsServiceRequest>,
    ) -> Result<tonic::Response<ExportMetricsServiceResponse>, tonic::Status> {
        self.0.lock().unwrap().metrics.push(req.into_inner());
        Ok(tonic::Response::new(Default::default()))
    }
}
#[tonic::async_trait]
impl LogsService for Capture {
    async fn export(
        &self,
        req: tonic::Request<ExportLogsServiceRequest>,
    ) -> Result<tonic::Response<ExportLogsServiceResponse>, tonic::Status> {
        self.0.lock().unwrap().logs.push(req.into_inner());
        Ok(tonic::Response::new(Default::default()))
    }
}
async fn traces(State(c): State<Capture>, headers: HeaderMap, body: Bytes) -> StatusCode {
    let mut d = c.0.lock().unwrap();
    d.headers.push(headers);
    d.traces
        .push(ExportTraceServiceRequest::decode(body).unwrap());
    StatusCode::OK
}
async fn metrics(State(c): State<Capture>, headers: HeaderMap, body: Bytes) -> StatusCode {
    let mut d = c.0.lock().unwrap();
    d.headers.push(headers);
    d.metrics
        .push(ExportMetricsServiceRequest::decode(body).unwrap());
    StatusCode::OK
}
async fn logs(State(c): State<Capture>, headers: HeaderMap, body: Bytes) -> StatusCode {
    let mut d = c.0.lock().unwrap();
    d.headers.push(headers);
    d.logs.push(ExportLogsServiceRequest::decode(body).unwrap());
    StatusCode::OK
}
async fn fixture(State(c): State<Capture>, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    if path.starts_with("/unsafe/") {
        c.0.lock()
            .unwrap()
            .upstream_headers
            .push(req.headers().clone());
        let broken = path.contains("broken");
        let stream = async_stream::stream! {for i in 0..5 {tokio::time::sleep(Duration::from_millis(30)).await;if broken&&i==2{yield Err(std::io::Error::other("fixture disconnect"));return;}yield Ok::<_,std::io::Error>(Bytes::from_static(b"image-bytes"));}};
        return Response::builder()
            .header("Content-Type", "image/jpeg")
            .body(Body::from_stream(stream))
            .unwrap();
    }
    if req.method() == "PUT" {
        // Delayed cache writes must not extend the HTTP response span.
        tokio::time::sleep(Duration::from_millis(350)).await;
        let body = axum::body::to_bytes(req.into_body(), usize::MAX)
            .await
            .unwrap();
        c.0.lock().unwrap().objects.insert(path, body.to_vec());
        return Response::builder()
            .header("ETag", "\"fixture\"")
            .body(Body::empty())
            .unwrap();
    }
    let data = c.0.lock().unwrap().objects.get(&path).cloned();
    match data {
        Some(data) => Response::builder()
            .header("Content-Type", "image/jpeg")
            .body(Body::from(data))
            .unwrap(),
        None => Response::builder()
            .status(404)
            .header("Content-Type", "application/xml")
            .body(Body::from("<Error><Code>NoSuchKey</Code></Error>"))
            .unwrap(),
    }
}
async fn http_server(c: Capture) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = Router::new()
        .route("/v1/traces", post(traces))
        .route("/v1/metrics", post(metrics))
        .route("/v1/logs", post(logs))
        .fallback(fixture)
        .with_state(c);
    (
        format!("http://{addr}"),
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        }),
    )
}
async fn grpc_server(c: Capture) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    (
        format!("http://{addr}"),
        tokio::spawn(async move {
            tonic::transport::Server::builder()
                .add_service(TraceServiceServer::new(c.clone()))
                .add_service(MetricsServiceServer::new(c.clone()))
                .add_service(LogsServiceServer::new(c))
                .serve_with_incoming(TcpListenerStream::new(listener))
                .await
                .unwrap();
        }),
    )
}
struct Service {
    child: Child,
    dir: tempfile::TempDir,
    url: String,
}
impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Service {
    async fn start(fixture: &str, env: &[(&str, &str)]) -> Self {
        let port = TcpListener::bind("127.0.0.1:0")
            .await
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let dir = tempfile::tempdir().unwrap();
        let log = File::create(dir.path().join("stdout")).unwrap();
        let err = File::create(dir.path().join("stderr")).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_imgproxy-s3-cache-proxy"));
        for (key, _) in std::env::vars() {
            if key.starts_with("OTEL_") {
                command.env_remove(key);
            }
        }
        command.current_dir(dir.path()).stdout(Stdio::from(log)).stderr(Stdio::from(err))
            .env("LISTEN_ADDRESS",format!("127.0.0.1:{port}")).env("IMGPROXY_URL",fixture)
            .env("S3_ENDPOINT_URL",fixture).env("S3_DEFAULT_REGION","us-east-1").env("S3_BUCKET_NAME","cache")
            .env("S3_ACCESS_KEY_ID","fixture").env("S3_SECRET_ACCESS_KEY","fixture-not-secret")
            .env("RUST_LOG","info").env("LOG_FORMAT","json").env("TOKIO_WORKER_THREADS","1")
            .env("OTEL_METRIC_EXPORT_INTERVAL","100").env("OTEL_BSP_SCHEDULE_DELAY","100").env("OTEL_BLRP_SCHEDULE_DELAY","100")
            .env("OTEL_EXPORTER_OTLP_TIMEOUT","200").env("OTEL_SERVICE_NAME","test-proxy")
            .env("OTEL_RESOURCE_ATTRIBUTES","service.version=test-release,deployment.environment.name=test,node.id=fixture-node");
        for (key, value) in env {
            command.env(key, value);
        }
        let child = command.spawn().unwrap();
        let mut service = Self {
            child,
            dir,
            url: format!("http://127.0.0.1:{port}"),
        };
        let client = reqwest::Client::new();
        for _ in 0..200 {
            if let Some(status) = service.child.try_wait().unwrap() {
                panic!(
                    "service exited {status}: {}",
                    fs::read_to_string(service.dir.path().join("stderr")).unwrap()
                );
            }
            if client
                .get(format!("{}/healthz", service.url))
                .send()
                .await
                .is_ok()
            {
                return service;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("service did not start");
    }
    fn output(&self) -> String {
        fs::read_to_string(self.dir.path().join("stdout")).unwrap()
    }
}
async fn wait_for(check: impl Fn() -> bool) {
    for _ in 0..200 {
        if check() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("telemetry condition timed out");
}
async fn image(service: &Service) {
    let response = reqwest::Client::new()
        .get(format!("{}/unsafe/slow-source", service.url))
        .header("Accept", "image/jpeg")
        .header(
            "traceparent",
            "00-11111111111111111111111111111111-2222222222222222-01",
        )
        .header("baggage", "tenant=fixture")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(
        response.bytes().await.unwrap().as_ref(),
        b"image-bytesimage-bytesimage-bytesimage-bytesimage-bytes"
    );
}
fn string_value(value: &Option<opentelemetry_proto::tonic::common::v1::AnyValue>) -> Option<&str> {
    match value.as_ref()?.value.as_ref()? {
        Value::StringValue(s) => Some(s),
        _ => None,
    }
}
fn assert_signals(c: &Capture, service: &Service) {
    let d = c.0.lock().unwrap();
    let spans: Vec<_> = d
        .traces
        .iter()
        .flat_map(|r| &r.resource_spans)
        .flat_map(|r| &r.scope_spans)
        .flat_map(|s| &s.spans)
        .collect();
    for name in [
        "http.request",
        "cache.lookup",
        "upstream.fetch",
        "cache.upload",
    ] {
        assert!(spans.iter().any(|s| s.name == name), "missing {name}");
    }
    let request = spans
        .iter()
        .find(|s| s.name == "http.request" && s.trace_id == [0x11; 16])
        .unwrap();
    assert_eq!(request.parent_span_id, [0x22; 8]);
    assert!(
        request.end_time_unix_nano - request.start_time_unix_nano >= 120_000_000,
        "duration must include streamed body"
    );
    assert!(spans.iter().any(|s| s.name == "cache.upload"
        && s.trace_id == request.trace_id
        && s.parent_span_id == request.span_id));
    let upload = spans
        .iter()
        .find(|s| s.name == "cache.upload" && s.trace_id == request.trace_id)
        .unwrap();
    assert!(
        request.end_time_unix_nano < upload.end_time_unix_nano,
        "background upload extended HTTP span"
    );
    let exported_logs: Vec<_> = d
        .logs
        .iter()
        .flat_map(|r| &r.resource_logs)
        .flat_map(|r| &r.scope_logs)
        .flat_map(|r| &r.log_records)
        .collect();
    assert!(
        exported_logs
            .iter()
            .any(|r| r.trace_id == [0x11; 16] && !r.span_id.is_empty()),
        "OTLP log lost trace context"
    );
    let output = service.output();
    let console: Vec<serde_json::Value> = output
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    assert!(
        console.iter().any(
            |v| v["trace_id"] == "11111111111111111111111111111111" && v["span_id"].is_string()
        ),
        "stdout log lost correlation: {output}"
    );
    assert!(console.iter().all(|v| v["service.name"] == "test-proxy"
        && v["service.version"] == "test-release"
        && v["node.id"] == "fixture-node"));
    for resources in d
        .traces
        .iter()
        .flat_map(|r| &r.resource_spans)
        .map(|r| &r.resource)
        .chain(
            d.metrics
                .iter()
                .flat_map(|r| &r.resource_metrics)
                .map(|r| &r.resource),
        )
        .chain(
            d.logs
                .iter()
                .flat_map(|r| &r.resource_logs)
                .map(|r| &r.resource),
        )
    {
        let attributes = &resources.as_ref().unwrap().attributes;
        assert!(
            attributes
                .iter()
                .any(|a| a.key == "service.name" && string_value(&a.value) == Some("test-proxy"))
        );
        assert!(attributes.iter().any(|a| a.key == "service.instance.id"));
    }
    let measurements: Vec<_> = d
        .metrics
        .iter()
        .flat_map(|r| &r.resource_metrics)
        .flat_map(|r| &r.scope_metrics)
        .flat_map(|r| &r.metrics)
        .collect();
    for name in [
        "image.proxy.requests",
        "image.proxy.request.duration",
        "image.cache.lookups",
        "image.cache.uploads",
        "image.upstream.requests",
        "image.proxy.response.bytes",
    ] {
        assert!(
            measurements.iter().any(|m| m.name == name),
            "missing metric {name}"
        );
    }
    for result in ["hit", "miss"] {
        assert!(measurements.iter().filter(|m|m.name=="image.cache.lookups").any(|m|matches!(&m.data,Some(Data::Sum(sum)) if sum.data_points.iter().any(|p|p.attributes.iter().any(|a|a.key=="result"&&string_value(&a.value)==Some(result))&&matches!(p.value,Some(Number::AsInt(v)) if v>0)))));
    }
    for metric in measurements {
        let attributes: Vec<_> = match metric.data.as_ref().unwrap() {
            Data::Sum(s) => s.data_points.iter().flat_map(|p| &p.attributes).collect(),
            Data::Histogram(h) => h.data_points.iter().flat_map(|p| &p.attributes).collect(),
            _ => vec![],
        };
        for a in attributes {
            assert!(
                matches!(
                    a.key.as_str(),
                    "result" | "http.route" | "http.request.method" | "http.response.status_code"
                ),
                "unbounded attribute: {}",
                a.key
            );
        }
    }
    let upstream = &d.upstream_headers[0];
    assert!(
        upstream["traceparent"]
            .to_str()
            .unwrap()
            .starts_with("00-11111111111111111111111111111111-")
    );
    assert_eq!(upstream["baggage"], "tenant=fixture");
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn http_and_grpc_export_all_signals_and_correlate_streaming_work() {
    for protocol in ["http/protobuf", "grpc"] {
        let capture = Capture::default();
        let (fixture, http_task) = http_server(capture.clone()).await;
        let (endpoint, grpc_task) = if protocol == "grpc" {
            let (e, t) = grpc_server(capture.clone()).await;
            (e, Some(t))
        } else {
            (fixture.clone(), None)
        };
        let service = Service::start(
            &fixture,
            &[
                ("OTEL_EXPORTER_OTLP_ENDPOINT", &endpoint),
                ("OTEL_EXPORTER_OTLP_PROTOCOL", protocol),
                ("OTEL_EXPORTER_OTLP_HEADERS", "x-fixture=otel"),
            ],
        )
        .await;
        image(&service).await;
        wait_for(|| !capture.0.lock().unwrap().objects.is_empty()).await;
        image(&service).await;
        wait_for(|| {
            let d = capture.0.lock().unwrap();
            !d.traces.is_empty() && !d.metrics.is_empty() && !d.logs.is_empty()
        })
        .await;
        tokio::time::sleep(Duration::from_millis(250)).await;
        assert_signals(&capture, &service);
        if protocol == "http/protobuf" {
            assert!(
                capture
                    .0
                    .lock()
                    .unwrap()
                    .headers
                    .iter()
                    .all(|h| h["x-fixture"] == "otel")
            );
        }
        drop(service);
        http_task.abort();
        if let Some(t) = grpc_task {
            t.abort();
        }
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn opt_in_disablement_and_unavailable_collector_preserve_service() {
    let capture = Capture::default();
    let (fixture, task) = http_server(capture.clone()).await;
    for env in [
        vec![],
        vec![("OTEL_TRACES_EXPORTER", "otlp")],
        vec![
            ("OTEL_EXPORTER_OTLP_ENDPOINT", fixture.as_str()),
            ("OTEL_SDK_DISABLED", "true"),
        ],
        vec![
            ("OTEL_EXPORTER_OTLP_ENDPOINT", fixture.as_str()),
            ("OTEL_TRACES_EXPORTER", "none"),
            ("OTEL_METRICS_EXPORTER", "none"),
            ("OTEL_LOGS_EXPORTER", "none"),
        ],
        vec![("OTEL_EXPORTER_OTLP_ENDPOINT", "http://127.0.0.1:9")],
    ] {
        let service = Service::start(&fixture, &env).await;
        image(&service).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(
            service
                .output()
                .contains("imgproxy-s3-cache-proxy listening")
        );
        let d = capture.0.lock().unwrap();
        assert!(d.traces.is_empty() && d.metrics.is_empty() && d.logs.is_empty());
        drop(d);
        drop(service);
    }
    task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn signal_specific_endpoint_enables_only_that_signal() {
    let capture = Capture::default();
    let (fixture, task) = http_server(capture.clone()).await;
    let endpoint = format!("{fixture}/v1/logs");
    let service = Service::start(
        &fixture,
        &[
            ("OTEL_EXPORTER_OTLP_PROTOCOL", "grpc"),
            ("OTEL_EXPORTER_OTLP_LOGS_ENDPOINT", &endpoint),
            ("OTEL_EXPORTER_OTLP_LOGS_PROTOCOL", "http/protobuf"),
        ],
    )
    .await;
    image(&service).await;
    wait_for(|| !capture.0.lock().unwrap().logs.is_empty()).await;
    let d = capture.0.lock().unwrap();
    assert!(d.traces.is_empty() && d.metrics.is_empty());
    drop(d);
    drop(service);
    task.abort();
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn sigterm_joins_uploads_and_flushes_all_signals() {
    let capture = Capture::default();
    let (fixture, task) = http_server(capture.clone()).await;
    let mut service = Service::start(
        &fixture,
        &[
            ("OTEL_EXPORTER_OTLP_ENDPOINT", &fixture),
            ("OTEL_METRIC_EXPORT_INTERVAL", "60000"),
            ("OTEL_BSP_SCHEDULE_DELAY", "60000"),
            ("OTEL_BLRP_SCHEDULE_DELAY", "60000"),
        ],
    )
    .await;
    image(&service).await;
    assert!(capture.0.lock().unwrap().traces.is_empty());
    assert!(
        Command::new("kill")
            .args(["-TERM", &service.child.id().to_string()])
            .status()
            .unwrap()
            .success()
    );
    for _ in 0..400 {
        if let Some(status) = service.child.try_wait().unwrap() {
            assert!(status.success(), "shutdown failed: {}", service.output());
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(
        service.child.try_wait().unwrap().is_some(),
        "graceful shutdown timed out"
    );
    let d = capture.0.lock().unwrap();
    assert!(!d.objects.is_empty(), "upload was not joined");
    assert!(
        !d.traces.is_empty() && !d.metrics.is_empty() && !d.logs.is_empty(),
        "shutdown did not flush all signals"
    );
    drop(d);
    drop(service);
    task.abort();
}

fn has_result(capture: &Capture, name: &str, result: &str) -> bool {
    let d = capture.0.lock().unwrap();
    d.metrics.iter().flat_map(|r|&r.resource_metrics).flat_map(|r|&r.scope_metrics).flat_map(|r|&r.metrics)
        .filter(|m|m.name==name).any(|m|matches!(&m.data,Some(Data::Sum(sum)) if sum.data_points.iter().any(|p|p.attributes.iter().any(|a|a.key=="result"&&string_value(&a.value)==Some(result))&&matches!(p.value,Some(Number::AsInt(v)) if v>0))))
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn body_failures_and_client_cancellation_are_measured() {
    use futures_util::StreamExt;
    let capture = Capture::default();
    let (fixture, task) = http_server(capture.clone()).await;
    let service = Service::start(&fixture, &[("OTEL_EXPORTER_OTLP_ENDPOINT", &fixture)]).await;
    let client = reqwest::Client::new();
    let failed = client
        .get(format!("{}/unsafe/broken-source", service.url))
        .send()
        .await
        .unwrap();
    assert!(failed.bytes().await.is_err());
    let response = client
        .get(format!("{}/unsafe/cancel-source", service.url))
        .send()
        .await
        .unwrap();
    let mut body = response.bytes_stream();
    assert!(body.next().await.unwrap().is_ok());
    drop(body);
    for result in ["error", "cancelled"] {
        wait_for(|| has_result(&capture, "image.proxy.requests", result)).await;
        wait_for(|| has_result(&capture, "image.upstream.requests", result)).await;
    }
    assert!(
        capture.0.lock().unwrap().objects.is_empty(),
        "incomplete image was cached"
    );
    drop(service);
    task.abort();
}
