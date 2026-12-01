use opentelemetry::{Context, trace::TraceContextExt};
use opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge;
use opentelemetry_sdk::{
    Resource,
    logs::{SdkLogger, SdkLoggerProvider},
};
use std::{
    fmt,
    time::{SystemTime, UNIX_EPOCH},
};
use tracing::{
    Event, Subscriber,
    field::{Field, Visit},
};
use tracing_opentelemetry::OpenTelemetrySpanExt;
use tracing_subscriber::{
    Layer,
    fmt::{FmtContext, FormatEvent, FormatFields, format::Writer},
    layer::Context as LayerContext,
    registry::LookupSpan,
};

// Activate context only for the synchronous event callback, never across await.
// The official bridge then places trace/span IDs in native OTLP LogRecord fields.
pub struct CorrelatedLogs(OpenTelemetryTracingBridge<SdkLoggerProvider, SdkLogger>);
impl CorrelatedLogs {
    pub fn new(provider: &SdkLoggerProvider) -> Self {
        Self(OpenTelemetryTracingBridge::new(provider))
    }
}
impl<S: Subscriber + for<'a> LookupSpan<'a>> Layer<S> for CorrelatedLogs {
    fn on_event(&self, event: &Event<'_>, ctx: LayerContext<'_, S>) {
        let _guard = event_context().attach();
        self.0.on_event(event, ctx);
    }
}
fn event_context() -> Context {
    tracing::Span::current().context()
}

pub struct Console {
    resource: Resource,
    json: bool,
}
impl Console {
    pub fn new(resource: Resource, json: bool) -> Self {
        Self { resource, json }
    }
}
#[derive(Default)]
struct Fields(serde_json::Map<String, serde_json::Value>);
impl Visit for Fields {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.0.insert(field.name().into(), value.into());
    }
    fn record_i64(&mut self, field: &Field, value: i64) {
        self.0.insert(field.name().into(), value.into());
    }
    fn record_u64(&mut self, field: &Field, value: u64) {
        self.0.insert(field.name().into(), value.into());
    }
    fn record_bool(&mut self, field: &Field, value: bool) {
        self.0.insert(field.name().into(), value.into());
    }
    fn record_f64(&mut self, field: &Field, value: f64) {
        self.0.insert(field.name().into(), serde_json::json!(value));
    }
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.record_str(field, &format!("{value:?}"));
    }
}
impl<S, N> FormatEvent<S, N> for Console
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(
        &self,
        _: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        let mut fields = Fields::default();
        event.record(&mut fields);
        fields
            .0
            .insert("level".into(), event.metadata().level().as_str().into());
        fields
            .0
            .insert("target".into(), event.metadata().target().into());
        fields.0.insert(
            "timestamp_ms".into(),
            (SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64)
                .into(),
        );
        for (key, value) in self.resource.iter() {
            fields.0.insert(key.to_string(), value.to_string().into());
        }
        let context = event_context();
        let span = context.span();
        let sc = span.span_context();
        if sc.is_valid() {
            fields
                .0
                .insert("trace_id".into(), sc.trace_id().to_string().into());
            fields
                .0
                .insert("span_id".into(), sc.span_id().to_string().into());
        }
        if self.json {
            writeln!(writer, "{}", serde_json::Value::Object(fields.0))
        } else {
            for (key, value) in fields.0 {
                write!(writer, "{key}={value} ")?;
            }
            writeln!(writer)
        }
    }
}
