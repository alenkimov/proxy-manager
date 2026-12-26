#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[allow(dead_code)]
mod icon;
mod routes;
mod state;
mod tray;
mod tray_i18n;
mod ui_embed;

use anyhow::{Context, Result};
use arc_swap::ArcSwap;
use clap::Parser;
use dashmap::DashSet;
use pm_checker::CheckerService;
use pm_checker::intel::OfflineIntelEngine;
use pm_core::crypto::SecretVault;
use pm_core::db::Store;
use pm_dataplane::{ActiveTunnelRegistry, DataPlaneContext, DataPlaneMetrics, run_listener};
use state::AppState;
use std::fs::OpenOptions;
use std::net::{SocketAddr, TcpStream as StdTcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU64};
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use tokio::sync::{RwLock, broadcast, mpsc};
use tokio_util::sync::CancellationToken;
use tracing::{error, info};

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

    /// External host:port advertised in slot proxy URLs and UI (useful behind Docker port mapping, e.g. 127.0.0.1:8080)
    #[arg(long, env = "PM_ADVERTISED_PROXY_ADDR")]
    advertised_proxy_addr: Option<String>,

    /// Address for the Control Plane REST API + Embedded Web UI
    #[arg(long, env = "PM_BIND_UI", default_value = "127.0.0.1:8090")]
    bind_ui: String,

    /// Directory for SQLite WAL database, master key, and offline Geo/IP-purity feeds
    #[arg(long, env = "PM_DATA_DIR")]
    data_dir: Option<PathBuf>,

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

    /// Optional URL returning a standard UPD-01 latest.json release manifest
    #[arg(long, env = "PM_RELEASES_URL")]
    releases_url: Option<String>,
}

fn main() {
    let cli = Cli::parse();
    let headless = cli.headless;
    let data_dir = resolve_data_dir(cli.data_dir.clone());
    init_logging(&data_dir, headless);

    if let Err(err) = run(cli, data_dir.clone()) {
        error!(error = %format!("{err:#}"), "proxy-manager fatal startup error");
        let log_path = data_dir.join("proxy-manager.log");
        show_fatal_error(&err, &log_path, headless);
        std::process::exit(1);
    }
}

fn resolve_data_dir(explicit: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = explicit {
        return dir;
    }
    // Check executable directory and up to 2 parents (e.g. target/release -> repo root)
    // so Windows autostart (which runs with CWD = System32) finds an existing local data/ DB.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            for ancestor in exe_dir.ancestors().take(3) {
                let candidate = ancestor.join("data");
                if candidate.join("proxy_manager.db").exists() {
                    return candidate;
                }
            }
        }
    }
    let cwd_data = PathBuf::from("./data");
    if cwd_data.join("proxy_manager.db").exists() {
        return cwd_data;
    }
    // On Windows, default to %LOCALAPPDATA%\proxy-manager so double-click / autostart from System32 always works.
    #[cfg(windows)]
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let trimmed = local_app_data.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("proxy-manager");
        }
    }
    cwd_data
}

fn init_logging(data_dir: &Path, headless: bool) {
    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "info,sqlx=warn".into());

    // On Windows GUI subsystem (non-headless), write logs to <data_dir>/proxy-manager.log.
    #[cfg(windows)]
    if !headless {
        let _ = std::fs::create_dir_all(data_dir);
        let log_path = data_dir.join("proxy-manager.log");
        if let Ok(meta) = std::fs::metadata(&log_path) {
            if meta.len() > 5 * 1024 * 1024 {
                let _ = std::fs::write(&log_path, b"");
            }
        }
        if let Ok(file) = OpenOptions::new().create(true).append(true).open(&log_path) {
            let _ = tracing_subscriber::fmt()
                .with_env_filter(env_filter)
                .with_ansi(false)
                .with_writer(std::sync::Mutex::new(file))
                .try_init();
            return;
        }
    }

    let _ = (data_dir, headless);
    let _ = tracing_subscriber::fmt()
        .with_env_filter(env_filter)
        .try_init();
}

fn run(cli: Cli, data_dir: PathBuf) -> Result<()> {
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
    let proxy_display = cli
        .advertised_proxy_addr
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{}:{}", display_host, proxy_addr.port()));
    let ui_display_host = if ui_addr.ip().is_unspecified() {
        "127.0.0.1".to_string()
    } else {
        ui_addr.ip().to_string()
    };
    let ui_url = format!("http://{}:{}", ui_display_host, ui_addr.port());

    // If launched interactively on Windows and another instance is already listening on ui_addr,
    // simply open the existing Web UI in the browser and exit cleanly.
    #[cfg(windows)]
    if !cli.headless {
        let probe_addr = SocketAddr::new(
            if ui_addr.ip().is_unspecified() {
                std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)
            } else {
                ui_addr.ip()
            },
            ui_addr.port(),
        );
        if StdTcpStream::connect_timeout(&probe_addr, Duration::from_millis(200)).is_ok() {
            info!(ui = %ui_url, "Existing proxy-manager instance detected; opening Web UI");
            let _ = open::that(&ui_url);
            return Ok(());
        }
    }

    // Build TWO isolated Tokio runtimes so heavy bulk checks in Control Plane NEVER add jitter to Data Plane snipers.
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

    // Bind both listeners eagerly so port conflicts surface immediately as clear startup errors.
    let dp_listener = dp_runtime
        .block_on(TcpListener::bind(proxy_addr))
        .with_context(|| format!("failed to bind Data Plane port {proxy_addr}"))?;
    let ui_listener = cp_runtime
        .block_on(TcpListener::bind(ui_addr))
        .with_context(|| format!("failed to bind Control Plane UI port {ui_addr}"))?;

    // Initialize Vault, SQLite WAL Store, initial RoutingSnapshot, and Checker on Control Plane runtime.
    let (app_state, dp_ctx, dp_rx, telemetry_rx) = cp_runtime.block_on(async {
        let vault = SecretVault::load_or_init(&data_dir)?;
        let db_path = data_dir.join("proxy_manager.db");
        let store = Store::connect(&db_path, vault, proxy_display.clone()).await?;
        let initial_snap = store.compile_routing_snapshot(1).await?;

        let snapshot = Arc::new(ArcSwap::from_pointee(initial_snap));
        let metrics = Arc::new(DataPlaneMetrics::default());
        let registry = Arc::new(ActiveTunnelRegistry::default());
        let (dp_tx, dp_rx) = mpsc::channel(4096);
        let (telemetry_tx, telemetry_rx) = mpsc::channel(512);
        let (sse_tx, _) = broadcast::channel(512);

        let intel = Arc::new(OfflineIntelEngine::load(&data_dir));
        let checker = CheckerService::new(store.clone(), intel, cli.check_concurrency);
        let initial_locale = store
            .get_app_setting("locale")
            .await
            .ok()
            .flatten()
            .and_then(|s| tray_i18n::TrayLocale::from_code(&s))
            .unwrap_or(tray_i18n::TrayLocale::En);

        let state = AppState {
            store,
            snapshot: snapshot.clone(),
            snapshot_ver: Arc::new(AtomicU64::new(1)),
            metrics: metrics.clone(),
            registry: registry.clone(),
            checker,
            in_flight_checks: Arc::new(DashSet::new()),
            telemetry_tx,
            sse_tx,
            allow_private_rotation: cli.allow_private_rotation,
            ui_url: ui_url.clone(),
            proxy_bind_display: proxy_display.clone(),
            locale: Arc::new(AtomicU8::new(initial_locale as u8)),
            started_at: Instant::now(),
            releases_url: cli.releases_url.clone().filter(|s| !s.trim().is_empty()),
            cached_release: Arc::new(RwLock::new(None)),
            shutdown: shutdown.clone(),
        };

        let dp_ctx = DataPlaneContext {
            snapshot,
            metrics,
            registry,
            events_tx: dp_tx,
        };

        Ok::<_, anyhow::Error>((state, dp_ctx, dp_rx, telemetry_rx))
    })?;

    // Start Data Plane listener on its dedicated Tokio runtime.
    let dp_shutdown = shutdown.clone();
    dp_runtime.spawn(async move {
        if let Err(e) = run_listener(dp_listener, dp_ctx, dp_shutdown).await {
            error!(error = %e, "Data Plane listener exited with error");
        }
    });

    // Start Control Plane HTTP API + Embedded UI + background workers on Control Plane runtime.
    let cp_state = app_state.clone();
    let cp_shutdown = shutdown.clone();
    cp_runtime.spawn(async move {
        cp_state.spawn_background_tasks(dp_rx, telemetry_rx);
        let router = routes::build_router(cp_state);
        info!(ui = %ui_url, proxy = %proxy_display, data_dir = %data_dir.display(), "proxy-manager Control Plane ready");
        let server = axum::serve(ui_listener, router).with_graceful_shutdown(async move {
            cp_shutdown.cancelled().await;
        });
        if let Err(e) = server.await {
            error!(error = %e, "Control Plane HTTP server error");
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
    dp_runtime.shutdown_timeout(Duration::from_secs(3));
    cp_runtime.shutdown_timeout(Duration::from_secs(3));
    Ok(())
}

fn show_fatal_error(err: &anyhow::Error, log_path: &Path, headless: bool) {
    let msg = format!(
        "proxy-manager failed to start:\n\n{err:#}\n\nLog file:\n{}",
        log_path.display()
    );
    eprintln!("{msg}");

    #[cfg(windows)]
    if !headless {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};

        let wide_msg: Vec<u16> = OsStr::new(&msg).encode_wide().chain(Some(0)).collect();
        let wide_title: Vec<u16> = OsStr::new("proxy-manager — Startup Error")
            .encode_wide()
            .chain(Some(0))
            .collect();
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                wide_msg.as_ptr(),
                wide_title.as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    }
    #[cfg(not(windows))]
    let _ = headless;
}
