use std::env;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Protocol {
    Http,
    Grpc,
}

#[derive(Debug)]
pub struct Signal {
    pub enabled: bool,
    pub protocol: Protocol,
}

pub fn signal_config(signal: &str, get: impl Fn(&str) -> Option<String>) -> Result<Signal, String> {
    let disabled = get("OTEL_SDK_DISABLED").is_some_and(|v| v.eq_ignore_ascii_case("true"));
    let exporter = get(&format!("OTEL_{signal}_EXPORTER")).unwrap_or_default();
    if disabled || exporter == "none" {
        return Ok(Signal {
            enabled: false,
            protocol: Protocol::Http,
        });
    }
    if !matches!(exporter.as_str(), "" | "otlp") {
        return Err(format!("OTEL_{signal}_EXPORTER must be otlp or none"));
    }
    let endpoint_keys = [
        format!("OTEL_EXPORTER_OTLP_{signal}_ENDPOINT"),
        "OTEL_EXPORTER_OTLP_ENDPOINT".into(),
    ];
    let endpoint = endpoint_keys
        .iter()
        .filter_map(|key| get(key))
        .find(|v| !v.trim().is_empty());
    let Some(endpoint) = endpoint else {
        return Ok(Signal {
            enabled: false,
            protocol: Protocol::Http,
        });
    };
    let url =
        reqwest::Url::parse(&endpoint).map_err(|_| format!("invalid OTLP {signal} endpoint"))?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err(format!("invalid OTLP {signal} endpoint"));
    }
    let protocol = get(&format!("OTEL_EXPORTER_OTLP_{signal}_PROTOCOL"))
        .or_else(|| get("OTEL_EXPORTER_OTLP_PROTOCOL"))
        .unwrap_or_else(|| "http/protobuf".into());
    let protocol = match protocol.as_str() {
        "http/protobuf" => Protocol::Http,
        "grpc" => Protocol::Grpc,
        _ => return Err(format!("unsupported OTLP {signal} protocol")),
    };
    Ok(Signal {
        enabled: true,
        protocol,
    })
}

pub fn from_env(signal: &str) -> Result<Signal, String> {
    signal_config(signal, |key| env::var(key).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn config(signal: &str, values: &[(&str, &str)]) -> Result<Signal, String> {
        signal_config(signal, |key| {
            values.iter().find(|v| v.0 == key).map(|v| v.1.to_owned())
        })
    }
    #[test]
    fn export_requires_an_endpoint() {
        assert!(!config("TRACES", &[]).unwrap().enabled);
        assert!(
            !config("TRACES", &[("OTEL_TRACES_EXPORTER", "otlp")])
                .unwrap()
                .enabled
        );
        assert!(
            config(
                "LOGS",
                &[("OTEL_EXPORTER_OTLP_ENDPOINT", "http://collector:4318")]
            )
            .unwrap()
            .enabled
        );
        assert!(
            !config(
                "METRICS",
                &[(
                    "OTEL_EXPORTER_OTLP_LOGS_ENDPOINT",
                    "http://collector:4318/v1/logs"
                )]
            )
            .unwrap()
            .enabled
        );
    }
    #[test]
    fn overrides_disable_and_protocol_validation() {
        let values = [
            ("OTEL_EXPORTER_OTLP_ENDPOINT", "http://collector:4318"),
            ("OTEL_EXPORTER_OTLP_PROTOCOL", "http/protobuf"),
            ("OTEL_EXPORTER_OTLP_TRACES_PROTOCOL", "grpc"),
        ];
        assert_eq!(config("TRACES", &values).unwrap().protocol, Protocol::Grpc);
        assert_eq!(config("LOGS", &values).unwrap().protocol, Protocol::Http);
        assert!(
            !config(
                "TRACES",
                &[
                    ("OTEL_SDK_DISABLED", "TRUE"),
                    ("OTEL_TRACES_EXPORTER", "invalid")
                ]
            )
            .unwrap()
            .enabled
        );
        assert!(
            !config(
                "TRACES",
                &[
                    ("OTEL_EXPORTER_OTLP_ENDPOINT", "http://collector:4318"),
                    ("OTEL_TRACES_EXPORTER", "none")
                ]
            )
            .unwrap()
            .enabled
        );
        assert!(config("LOGS", &[("OTEL_LOGS_EXPORTER", "other")]).is_err());
        assert!(
            config(
                "TRACES",
                &[("OTEL_EXPORTER_OTLP_ENDPOINT", "file:///tmp/x")]
            )
            .is_err()
        );
        assert!(
            config(
                "TRACES",
                &[
                    ("OTEL_EXPORTER_OTLP_ENDPOINT", "http://collector"),
                    ("OTEL_EXPORTER_OTLP_PROTOCOL", "invalid")
                ]
            )
            .is_err()
        );
    }
}
