#[allow(dead_code)]
mod icon;
mod routes;
mod state;
mod tray;
mod ui_embed;

use anyhow::{Context, Result};
use arc_swap::ArcSwap;
use clap::Parser;
use pm_checker::CheckerService;
use pm_checker::intel::OfflineIntelEngine;
use pm_core::crypto::SecretVault;
use pm_core::db::Store;
use pm_dataplane::{ActiveTunnelRegistry, DataPlaneContext, DataPlaneMetrics, run_listener};
use state::AppState;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use tokio::net::TcpListener;
use tokio::sync::{broadcast, mpsc};
use tokio_util::sync::CancellationToken;
use tracing::info;

#[derive(Debug, Parser)]
#[command(
    name = "proxy-manager",
    version,
    about = "Ultra-low-latency multi-project SOCKS5/HTTP CONNECT proxy router & control plane"
)]
struct Cli {
    /// Address for the Data Plane mixed SOCKS5 / HTTP CONNECT listener
    #[arg(long, env = "PM_BIND_PROXY", default_value = "127.0.0.1:1080")]
    bind_proxy: String,

    /// Address for the Control Plane REST API + Embedded Web UI
    #[arg(long, env = "PM_BIND_UI", default_value = "127.0.0.1:8090")]
    bind_ui: String,

    /// Directory for SQLite WAL database, master key, and offline Geo/IP-purity feeds
    #[arg(long, env = "PM_DATA_DIR", default_value = "./data")]
    data_dir: PathBuf,

    /// Run without system tray icon (default on Linux / Docker; opt-in on Windows)
    #[arg(long, env = "PM_HEADLESS", default_value_t = false)]
    headless: bool,

    /// Open Web UI in the default browser on startup
    #[arg(long, env = "PM_OPEN_UI", default_value_t = false)]
    open_ui: bool,

    /// Allow mobile rotation webhook URLs pointing to private LAN IPs (e.g., local 4G dongle)
    #[arg(long, env = "PM_ALLOW_PRIVATE_ROTATION", default_value_t = false)]
    allow_private_rotation: bool,

    /// Maximum concurrent workers during bulk proxy checks
    #[arg(long, env = "PM_CHECK_CONCURRENCY", default_value_t = 32)]
    check_concurrency: usize,
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,sqlx=warn".into()),
        )
        .init();

    let cli = Cli::parse();
    let proxy_addr: SocketAddr = cli
        .bind_proxy
        .parse()
        .with_context(|| format!("invalid PM_BIND_PROXY '{}'", cli.bind_proxy))?;
    let ui_addr: SocketAddr = cli
        .bind_ui
        .parse()
        .with_context(|| format!("invalid PM_BIND_UI '{}'", cli.bind_ui))?;

    let display_host = if proxy_addr.ip().is_unspecified() {
        "127.0.0.1".to_string()
    } else {
        proxy_addr.ip().to_string()
    };
    let proxy_display = format!("{}:{}", display_host, proxy_addr.port());
    let ui_display_host = if ui_addr.ip().is_unspecified() {
        "127.0.0.1".to_string()
    } else {
        ui_addr.ip().to_string()
    };
    let ui_url = format!("http://{}:{}", ui_display_host, ui_addr.port());

    // Build TWO isolated Tokio runtimes so heavy bulk checks in Control Plane NEVER add jitter to Data Plane snipers!
    let dp_runtime = tokio::runtime::Builder::new_multi_thread()
        .thread_name("pm-dataplane")
        .worker_threads(2)
        .enable_all()
        .build()
        .context("failed to build Data Plane Tokio runtime")?;

    let cp_runtime = tokio::runtime::Builder::new_multi_thread()
        .thread_name("pm-controlplane")
        .worker_threads(2)
        .enable_all()
        .build()
        .context("failed to build Control Plane Tokio runtime")?;

    let shutdown = CancellationToken::new();

    // Initialize Vault, SQLite WAL Store, initial RoutingSnapshot, and Checker on Control Plane runtime.
    let (app_state, dp_ctx, dp_rx) = cp_runtime.block_on(async {
        let vault = SecretVault::load_or_init(&cli.data_dir)?;
        let db_path = cli.data_dir.join("proxy_manager.db");
        let store = Store::connect(&db_path, vault, proxy_display.clone()).await?;
        let initial_snap = store.compile_routing_snapshot(1).await?;

        let snapshot = Arc::new(ArcSwap::from_pointee(initial_snap));
        let metrics = Arc::new(DataPlaneMetrics::default());
        let registry = Arc::new(ActiveTunnelRegistry::default());
        let (dp_tx, dp_rx) = mpsc::channel(4096);
        let (sse_tx, _) = broadcast::channel(512);

        let intel = Arc::new(OfflineIntelEngine::load(&cli.data_dir));
        let checker = CheckerService::new(store.clone(), intel, cli.check_concurrency);

        let state = AppState {
            store,
            snapshot: snapshot.clone(),
            snapshot_ver: Arc::new(AtomicU64::new(1)),
            metrics: metrics.clone(),
            registry: registry.clone(),
            checker,
            sse_tx,
            allow_private_rotation: cli.allow_private_rotation,
            ui_url: ui_url.clone(),
            proxy_bind_display: proxy_display.clone(),
            shutdown: shutdown.clone(),
        };

        let dp_ctx = DataPlaneContext {
            snapshot,
            metrics,
            registry,
            events_tx: dp_tx,
        };

        Ok::<_, anyhow::Error>((state, dp_ctx, dp_rx))
    })?;

    // Start Data Plane listener on its dedicated Tokio runtime.
    let dp_shutdown = shutdown.clone();
    dp_runtime.spawn(async move {
        match TcpListener::bind(proxy_addr).await {
            Ok(listener) => {
                if let Err(e) = run_listener(listener, dp_ctx, dp_shutdown).await {
                    tracing::error!(error = %e, "Data Plane listener exited with error");
                }
            }
            Err(e) => {
                tracing::error!(bind = %proxy_addr, error = %e, "Failed to bind Data Plane port");
            }
        }
    });

    // Start Control Plane HTTP API + Embedded UI + background workers on Control Plane runtime.
    let cp_state = app_state.clone();
    let cp_shutdown = shutdown.clone();
    cp_runtime.spawn(async move {
        cp_state.spawn_background_tasks(dp_rx);
        let router = routes::build_router(cp_state);
        match TcpListener::bind(ui_addr).await {
            Ok(listener) => {
                info!(ui = %ui_url, proxy = %proxy_display, "proxy-manager Control Plane ready");
                let server = axum::serve(listener, router).with_graceful_shutdown(async move {
                    cp_shutdown.cancelled().await;
                });
                if let Err(e) = server.await {
                    tracing::error!(error = %e, "Control Plane HTTP server error");
                }
            }
            Err(e) => {
                tracing::error!(bind = %ui_addr, error = %e, "Failed to bind Control Plane UI port");
            }
        }
    });

    // Install Ctrl+C signal handler.
    let sig_shutdown = shutdown.clone();
    cp_runtime.spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            info!("Shutdown signal received");
            sig_shutdown.cancel();
        }
    });

    if cli.open_ui {
        let _ = open::that(&app_state.ui_url);
    }

    // On Windows (unless --headless), run the native system tray icon loop on the main thread.
    #[cfg(windows)]
    if !cli.headless {
        tray::platform::run_tray_loop(app_state, cp_runtime.handle().clone(), shutdown.clone());
    } else {
        cp_runtime.block_on(shutdown.cancelled());
    }

    #[cfg(not(windows))]
    {
        let _ = cli.headless;
        cp_runtime.block_on(shutdown.cancelled());
    }

    info!("Shutting down runtimes...");
    dp_runtime.shutdown_timeout(std::time::Duration::from_secs(3));
    cp_runtime.shutdown_timeout(std::time::Duration::from_secs(3));
    Ok(())
}
