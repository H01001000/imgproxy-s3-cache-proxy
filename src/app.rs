use axum::{Router, middleware::from_fn_with_state};
use http::Method;
use tower_http::cors::CorsLayer;

use crate::{routes, state::AppState};

pub fn build_app(state: AppState) -> Router {
    Router::<AppState>::new()
        .merge(routes::router())
        .layer(
            CorsLayer::new()
                .allow_methods([
                    Method::GET,
                    Method::POST,
                    Method::PUT,
                    Method::PATCH,
                    Method::DELETE,
                ])
                .allow_origin(tower_http::cors::Any),
        )
        .layer(from_fn_with_state(
            state.clone(),
            crate::routes::request_context::attach_request_context,
        ))
        .with_state(state)
}
