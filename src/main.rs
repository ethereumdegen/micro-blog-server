mod auth;
mod db;
mod error;
mod handlers;
mod manifest;
mod models;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::routing::get;
use axum::Router;
use sqlx::SqlitePool;
use tower_governor::governor::GovernorConfigBuilder;
use tower_governor::key_extractor::SmartIpKeyExtractor;
use tower_governor::GovernorLayer;
use tower_http::trace::TraceLayer;

/// Shared application state handed to every handler.
#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    /// The bearer token required to write posts. Read once from
    /// `EXTERNAL_API_KEY` at startup.
    pub api_key: Arc<String>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing();

    let api_key = std::env::var("EXTERNAL_API_KEY")
        .map_err(|_| anyhow::anyhow!("EXTERNAL_API_KEY must be set"))?;
    if api_key.trim().is_empty() {
        anyhow::bail!("EXTERNAL_API_KEY must not be empty");
    }

    let database_url =
        std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://data/blog.db".to_string());
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8080);

    let pool = db::init_pool(&database_url).await?;
    tracing::info!(%database_url, "database ready");

    let state = AppState {
        pool,
        api_key: Arc::new(api_key),
    };

    // Rate limiting: token-bucket per client IP. `per_second` is the steady
    // refill rate; `burst_size` is how many requests can arrive at once.
    // Tunable via RATE_LIMIT_PER_SECOND / RATE_LIMIT_BURST env vars.
    let per_second = env_u64("RATE_LIMIT_PER_SECOND", 2);
    let burst = env_u32("RATE_LIMIT_BURST", 10);
    let governor_conf = Arc::new(
        GovernorConfigBuilder::default()
            .per_second(per_second)
            .burst_size(burst)
            // Use X-Forwarded-For etc. so we rate-limit the real client, not
            // Railway's proxy. Falls back to the peer IP.
            .key_extractor(SmartIpKeyExtractor)
            .finish()
            .expect("valid rate limiter config"),
    );

    // Periodically evict stale per-IP buckets to bound memory.
    let limiter = governor_conf.limiter().clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(60));
        loop {
            interval.tick().await;
            limiter.retain_recent();
        }
    });

    let app = Router::new()
        .route("/health", get(handlers::health))
        // Self-describing manifest so agents can discover the protocol at runtime.
        .route("/agents.json", get(manifest::agents_json))
        .route("/.well-known/agents.json", get(manifest::agents_json))
        .route(
            "/posts",
            get(handlers::list_posts).post(handlers::create_post),
        )
        .route("/posts/:id", get(handlers::get_post))
        .layer(GovernorLayer {
            config: governor_conf,
        })
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("micro-blog-server listening on {addr}");

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;

    Ok(())
}

fn init_tracing() {
    use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};
    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with(tracing_subscriber::fmt::layer())
        .init();
}

fn env_u64(key: &str, default: u64) -> u64 {
    std::env::var(key).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn env_u32(key: &str, default: u32) -> u32 {
    std::env::var(key).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// Resolve when the process receives SIGINT (Ctrl-C) or SIGTERM (container stop),
/// allowing in-flight requests to finish.
async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c().await.ok();
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    tracing::info!("shutdown signal received");
}
