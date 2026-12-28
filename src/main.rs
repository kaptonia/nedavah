use anyhow::{Context, Result};
use nedavah::{config::Config, web, App};

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "nedavah=info,warn".into())).with_target(false).init();
    let path = std::env::args().nth(1).unwrap_or_else(|| "config.toml".into());
    let cfg = Config::load(&path)?;
    for c in &cfg.chains { tracing::info!("chain {} {}", c.id, c.name_en) }
    let app = App::new(cfg)?;
    for c in &app.chains {
        let id = c.rpc.chain_id().await.with_context(|| format!("chain {}", c.cfg.id))?;
        anyhow::ensure!(id == c.cfg.id, "the node for chain {} answers for chain {id}", c.cfg.id);
    }
    app.start();
    let at = tokio::net::TcpListener::bind(&app.cfg.listen).await.with_context(|| app.cfg.listen.clone())?;
    tracing::info!("nedavah at {}", app.cfg.origin);
    axum::serve(at, web::router(app).into_make_service_with_connect_info::<std::net::SocketAddr>()).with_graceful_shutdown(async { let _ = tokio::signal::ctrl_c().await; }).await?;
    Ok(())
}
