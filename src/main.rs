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
    // Told to stop, it lets what is under way finish and is gone in three seconds. A page's live
    // stream never ends of itself: waiting for that would leave this process at work on the same
    // books beside the one that follows it, telling its news to nobody.
    let (stop, stopped) = tokio::sync::watch::channel(false);
    tokio::spawn(async move {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("signals");
        tokio::select! { _ = tokio::signal::ctrl_c() => {} _ = term.recv() => {} }
        let _ = stop.send(true);
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        std::process::exit(0);
    });
    let mut s = stopped.clone();
    axum::serve(at, web::router(app).into_make_service_with_connect_info::<std::net::SocketAddr>()).with_graceful_shutdown(async move { let _ = s.wait_for(|x| *x).await; }).await?;
    Ok(())
}
