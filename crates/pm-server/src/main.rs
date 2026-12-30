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

fn find_cargo_workspace_root(exe_dir: &Path) -> Option<PathBuf> {
    // Detect Cargo output layouts: target/, target/<profile>/, target/<triple>/<profile>/
    for ancestor in exe_dir.ancestors().take(3) {
        if ancestor
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("target"))
        {
            return ancestor.parent().map(Path::to_path_buf);
        }
    }
    None
}

fn resolve_data_dir(explicit: Option<PathBuf>) -> PathBuf {
    let exe_path = std::env::current_exe().ok();
    let local_app_data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let xdg_data_home = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    let home_dir = std::env::var_os("HOME").map(PathBuf::from);
    resolve_data_dir_from(
        explicit,
        exe_path.as_deref(),
        local_app_data.as_deref(),
        xdg_data_home.as_deref(),
        home_dir.as_deref(),
    )
}

fn resolve_data_dir_from(
    explicit: Option<PathBuf>,
    exe_path: Option<&Path>,
    local_app_data: Option<&Path>,
    xdg_data_home: Option<&Path>,
    home_dir: Option<&Path>,
) -> PathBuf {
    if let Some(dir) = explicit {
        return dir;
    }

    // Never resolve relative to CWD and never store data/ inside Cargo target/ folders.
    if let Some(exe_dir) = exe_path.and_then(Path::parent) {
        if let Some(repo_root) = find_cargo_workspace_root(exe_dir) {
            let repo_data = repo_root.join("data");
            if repo_data.join("proxy_manager.db").exists() {
                return repo_data;
            }
        } else {
            let portable = exe_dir.join("data");
            if portable.join("proxy_manager.db").exists() {
                return portable;
            }
        }
    }

    #[cfg(windows)]
    if let Some(base) = local_app_data.filter(|p| !p.as_os_str().is_empty()) {
        return base.join("proxy-manager");
    }

    #[cfg(not(windows))]
    {
        if let Some(xdg) = xdg_data_home.filter(|p| !p.as_os_str().is_empty()) {
            return xdg.join("proxy-manager");
        }
        if let Some(home) = home_dir.filter(|p| !p.as_os_str().is_empty()) {
            return home.join(".local").join("share").join("proxy-manager");
        }
    }

    let _ = (local_app_data, xdg_data_home, home_dir);

    if let Some(exe_dir) = exe_path.and_then(Path::parent) {
        if let Some(repo_root) = find_cargo_workspace_root(exe_dir) {
            return repo_root.join("data");
        }
        return exe_dir.join("data");
    }

    std::env::temp_dir().join("proxy-manager")
}

fn init_logging(data_dir: &Path, headless: bool) {
    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "info,sqlx=warn".into());

    // On Windows GUI subsystem (non-headless), write logs to <data_dir>/proxy-manager.log.
    #[cfg(windows)]
    if !headless {
        let _ = std::fs::create_dir_all(data_dir);
        let log_path = data_dir.join("proxy-manager.log");
        if let Ok(meta) = std::fs::metadata(&log_path)
            && meta.len() > 5 * 1024 * 1024
        {
            let _ = std::fs::write(&log_path, b"");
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_data_dir_ignores_target_release_and_cwd() {
        let root = std::env::temp_dir().join(format!("pm_data_dir_test_{}", std::process::id()));
        let target_release = root.join("target").join("release");
        let stale_target_data = target_release.join("data");
        let repo_data = root.join("data");
        let local_app = root.join("local_app_data");
        let exe = target_release.join("proxy-manager.exe");

        std::fs::create_dir_all(&stale_target_data).unwrap();
        std::fs::write(stale_target_data.join("proxy_manager.db"), b"stale").unwrap();

        // Even if a stale DB exists inside target/release/data, it must NEVER be selected.
        let without_repo_db = resolve_data_dir_from(
            None,
            Some(&exe),
            Some(&local_app),
            Some(&local_app),
            Some(&local_app),
        );
        assert_ne!(without_repo_db, stale_target_data);
        assert_eq!(without_repo_db, local_app.join("proxy-manager"));

        // Once <repo>/data/proxy_manager.db exists, running from target/release picks <repo>/data.
        std::fs::create_dir_all(&repo_data).unwrap();
        std::fs::write(repo_data.join("proxy_manager.db"), b"real").unwrap();
        let with_repo_db = resolve_data_dir_from(
            None,
            Some(&exe),
            Some(&local_app),
            Some(&local_app),
            Some(&local_app),
        );
        assert_eq!(with_repo_db, repo_data);

        // Explicit --data-dir always wins.
        let explicit = root.join("custom");
        assert_eq!(
            resolve_data_dir_from(
                Some(explicit.clone()),
                Some(&exe),
                Some(&local_app),
                None,
                None
            ),
            explicit
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}
