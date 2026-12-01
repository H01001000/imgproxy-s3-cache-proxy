use crate::config::AppConfig;

#[derive(Clone, Debug)]
pub struct AppState {
    pub config: AppConfig,
    pub metrics: crate::observability::metrics::Metrics,
    pub uploads: tokio_util::task::TaskTracker,
    pub stop_uploads: tokio_util::sync::CancellationToken,
}

impl AppState {
    pub fn new(config: AppConfig) -> Self {
        Self {
            config,
            metrics: crate::observability::metrics::Metrics::new(),
            uploads: tokio_util::task::TaskTracker::new(),
            stop_uploads: tokio_util::sync::CancellationToken::new(),
        }
    }
}
