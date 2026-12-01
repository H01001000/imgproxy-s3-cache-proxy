use dotenv::dotenv;
use imgproxy_s3_cache_proxy::{
    app::build_app, config::AppConfig, observability::Telemetry, state::AppState,
};
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    dotenv().ok();
    let telemetry = tokio::task::spawn_blocking(Telemetry::init).await??;
    let result = run().await;
    tokio::task::spawn_blocking(move || telemetry.shutdown()).await?;
    result
}
async fn run() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let config = AppConfig::from_env()?;
    let listener = tokio::net::TcpListener::bind(config.listen_address).await?;
    tracing::info!(address=%listener.local_addr()?,"imgproxy-s3-cache-proxy listening");
    let state = AppState::new(config);
    let uploads = state.uploads.clone();
    let cancel = state.stop_uploads.clone();
    let result = axum::serve(listener, build_app(state))
        .with_graceful_shutdown(shutdown_signal())
        .await;
    uploads.close();
    if tokio::time::timeout(Duration::from_secs(5), uploads.wait())
        .await
        .is_err()
    {
        tracing::warn!("Cancelling pending cache uploads during shutdown");
        cancel.cancel();
        uploads.wait().await;
    }
    result?;
    Ok(())
}
async fn shutdown_signal() {
    #[cfg(unix)]
    {
        if let Ok(mut terminate) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            tokio::select! { _=tokio::signal::ctrl_c()=>{}, _=terminate.recv()=>{} }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}
