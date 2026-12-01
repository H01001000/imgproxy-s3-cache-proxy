pub mod config;
pub mod logging;
pub mod metrics;

use config::Protocol;
use opentelemetry::{KeyValue, global, trace::TracerProvider as _};
use opentelemetry_otlp::{Protocol as OtlpProtocol, WithExportConfig};
use opentelemetry_sdk::{
    Resource,
    logs::SdkLoggerProvider,
    metrics::SdkMeterProvider,
    propagation::{BaggagePropagator, TraceContextPropagator},
    resource::EnvResourceDetector,
    trace::{IdGenerator, RandomIdGenerator, Sampler, SdkTracerProvider},
};
use std::{
    env,
    time::{Duration, Instant},
};
use tracing_subscriber::{EnvFilter, filter::filter_fn, prelude::*};

type Error = Box<dyn std::error::Error + Send + Sync>;

pub struct Telemetry {
    traces: SdkTracerProvider,
    metrics: SdkMeterProvider,
    logs: SdkLoggerProvider,
}

impl Telemetry {
    pub fn init() -> Result<Self, Error> {
        // Validate all configuration before allocating exporters or worker threads.
        let traces = config::from_env("TRACES")?;
        let metrics = config::from_env("METRICS")?;
        let logs = config::from_env("LOGS")?;
        let format = env::var("LOG_FORMAT").unwrap_or_else(|_| "json".into());
        if !matches!(format.as_str(), "json" | "text") {
            return Err("LOG_FORMAT must be json or text".into());
        }
        let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
        let resource = Resource::builder()
            .with_attributes([
                KeyValue::new("service.name", "imgproxy-s3-cache-proxy"),
                KeyValue::new(
                    "service.version",
                    env::var("SERVICE_VERSION")
                        .unwrap_or_else(|_| env!("CARGO_PKG_VERSION").into()),
                ),
                KeyValue::new(
                    "service.instance.id",
                    RandomIdGenerator::default().new_trace_id().to_string(),
                ),
                KeyValue::new("deployment.environment.name", "development"),
            ])
            .with_detector(Box::new(EnvResourceDetector::new()))
            .with_attributes(
                env::var("OTEL_SERVICE_NAME")
                    .ok()
                    .filter(|v| !v.trim().is_empty())
                    .map(|v| KeyValue::new("service.name", v)),
            )
            .build();
        let mut tb = SdkTracerProvider::builder().with_resource(resource.clone());
        if env::var("OTEL_SDK_DISABLED").is_ok_and(|v| v.eq_ignore_ascii_case("true")) {
            tb = tb.with_sampler(Sampler::AlwaysOff);
        }
        if traces.enabled {
            let exporter = match traces.protocol {
                Protocol::Http => opentelemetry_otlp::SpanExporter::builder()
                    .with_http()
                    .with_protocol(OtlpProtocol::HttpBinary)
                    .build()?,
                Protocol::Grpc => opentelemetry_otlp::SpanExporter::builder()
                    .with_tonic()
                    .build()?,
            };
            tb = tb.with_batch_exporter(exporter);
        }
        let mut mb = SdkMeterProvider::builder().with_resource(resource.clone());
        if metrics.enabled {
            let exporter = match metrics.protocol {
                Protocol::Http => opentelemetry_otlp::MetricExporter::builder()
                    .with_http()
                    .with_protocol(OtlpProtocol::HttpBinary)
                    .build()?,
                Protocol::Grpc => opentelemetry_otlp::MetricExporter::builder()
                    .with_tonic()
                    .build()?,
            };
            mb = mb.with_periodic_exporter(exporter);
        }
        let mut lb = SdkLoggerProvider::builder().with_resource(resource.clone());
        if logs.enabled {
            let exporter = match logs.protocol {
                Protocol::Http => opentelemetry_otlp::LogExporter::builder()
                    .with_http()
                    .with_protocol(OtlpProtocol::HttpBinary)
                    .build()?,
                Protocol::Grpc => opentelemetry_otlp::LogExporter::builder()
                    .with_tonic()
                    .build()?,
            };
            lb = lb.with_batch_exporter(exporter);
        }
        let telemetry = Self {
            traces: tb.build(),
            metrics: mb.build(),
            logs: lb.build(),
        };
        let subscriber = tracing_subscriber::registry()
            .with(
                tracing_opentelemetry::layer()
                    .with_tracer(telemetry.traces.tracer("imgproxy-s3-cache-proxy"))
                    .with_filter(filter_fn(|meta| {
                        meta.target().starts_with("imgproxy_s3_cache_proxy")
                    })),
            )
            .with(
                logging::CorrelatedLogs::new(&telemetry.logs)
                    .with_filter(filter_fn(|meta| {
                        meta.target().starts_with("imgproxy_s3_cache_proxy")
                    }))
                    .with_filter(filter.clone()),
            )
            .with(
                tracing_subscriber::fmt::layer()
                    .event_format(logging::Console::new(resource, format == "json"))
                    .with_writer(std::io::stdout)
                    .with_filter(filter),
            );
        subscriber.try_init()?;
        global::set_tracer_provider(telemetry.traces.clone());
        global::set_meter_provider(telemetry.metrics.clone());
        global::set_text_map_propagator(
            opentelemetry::propagation::TextMapCompositePropagator::new(vec![
                Box::new(TraceContextPropagator::new()),
                Box::new(BaggagePropagator::new()),
            ]),
        );
        Ok(telemetry)
    }

    pub fn shutdown(self) {
        let deadline = Instant::now() + Duration::from_secs(5);
        for result in [
            self.traces
                .shutdown_with_timeout(deadline.saturating_duration_since(Instant::now())),
            self.metrics
                .shutdown_with_timeout(deadline.saturating_duration_since(Instant::now())),
            self.logs
                .shutdown_with_timeout(deadline.saturating_duration_since(Instant::now())),
        ] {
            if let Err(error) = result {
                tracing::warn!(target: "telemetry_transport", %error, "Telemetry shutdown failed");
            }
        }
    }
}

pub fn propagation_headers(context: &opentelemetry::Context) -> http::HeaderMap {
    struct Headers(http::HeaderMap);
    impl opentelemetry::propagation::Injector for Headers {
        fn set(&mut self, key: &str, value: String) {
            if let (Ok(key), Ok(value)) = (
                http::header::HeaderName::from_bytes(key.as_bytes()),
                http::HeaderValue::from_str(&value),
            ) {
                self.0.insert(key, value);
            }
        }
    }
    let mut headers = Headers(http::HeaderMap::new());
    global::get_text_map_propagator(|p| p.inject_context(context, &mut headers));
    headers.0
}
