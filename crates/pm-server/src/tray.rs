#[cfg(windows)]
pub mod platform {
    use crate::icon::{TrayBadge, render_prism_rgba};
    use crate::state::AppState;
    use crate::tray_i18n::{format_status_line, strings};
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::time::{Duration, Instant};
    use tokio::runtime::Handle;
    use tokio_util::sync::CancellationToken;
    use tracing::{info, warn};
    use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ, RegCloseKey, RegDeleteValueW, RegOpenKeyExW,
        RegQueryValueExW, RegSetValueExW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage, WM_QUIT,
    };

    const AUTOSTART_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const AUTOSTART_VALUE: &str = "ProxyManager";

    pub fn run_tray_loop(state: AppState, cp_handle: Handle, shutdown: CancellationToken) {
        let ui_url = state.ui_url.clone();
        let mut active_locale = state.current_locale();
        let normal_icon = make_prism_tray_icon(TrayBadge::None);
        let warn_icon = make_prism_tray_icon(TrayBadge::Warning);
        let crit_icon = make_prism_tray_icon(TrayBadge::Critical);

        // On Windows logon, Explorer's taskbar notification area can take a few seconds to appear;
        // retry up to 30s before falling back to headless wait.
        let mut built: Option<(
            tray_icon::TrayIcon,
            MenuItem,
            MenuItem,
            MenuItem,
            CheckMenuItem,
            MenuItem,
        )> = None;

        for attempt in 1..=30 {
            if shutdown.is_cancelled() {
                return;
            }
            let tr = strings(active_locale);
            let menu = Menu::new();
            let item_open = MenuItem::new(tr.open_ui, true, None);
            let item_status = MenuItem::new(
                format!("{}: {}", tr.proxy_prefix, state.proxy_bind_display),
                false,
                None,
            );
            let item_check = MenuItem::new(tr.check_all, true, None);
            let item_autostart =
                CheckMenuItem::new(tr.autostart, true, is_autostart_enabled(), None);
            let item_quit = MenuItem::new(tr.quit, true, None);

            let _ = menu.append(&item_open);
            let _ = menu.append(&item_status);
            let _ = menu.append(&PredefinedMenuItem::separator());
            let _ = menu.append(&item_check);
            let _ = menu.append(&item_autostart);
            let _ = menu.append(&PredefinedMenuItem::separator());
            let _ = menu.append(&item_quit);

            match TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_tooltip(format!("proxy-manager — {}", ui_url))
                .with_icon(normal_icon.clone())
                .build()
            {
                Ok(t) => {
                    if attempt > 1 {
                        info!(attempt, "Windows tray icon initialized after taskbar became ready");
                    }
                    built = Some((t, item_open, item_status, item_check, item_autostart, item_quit));
                    break;
                }
                Err(e) => {
                    if attempt == 1 || attempt == 30 {
                        warn!(attempt, error = %e, "Windows tray icon creation failed");
                    }
                    if attempt < 30 {
                        std::thread::sleep(Duration::from_secs(1));
                    }
                }
            }
        }

        let Some((tray, item_open, item_status, item_check, item_autostart, item_quit)) = built else {
            warn!("Failed to create Windows tray icon after 30s; falling back to headless wait");
            cp_handle.block_on(shutdown.cancelled());
            return;
        };

        let open_id = item_open.id().clone();
        let check_id = item_check.id().clone();
        let autostart_id = item_autostart.id().clone();
        let quit_id = item_quit.id().clone();

        let mut last_refresh = Instant::now()
            .checked_sub(Duration::from_secs(10))
            .unwrap_or_else(Instant::now);

        // Single-threaded Win32 message pump keeps TrayIcon and MenuItem safely on the UI thread.
        loop {
            if shutdown.is_cancelled() {
                break;
            }

            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    if msg.message == WM_QUIT {
                        shutdown.cancel();
                        return;
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }

            while let Ok(ev) = MenuEvent::receiver().try_recv() {
                if ev.id == open_id {
                    let _ = open::that(&ui_url);
                } else if ev.id == check_id {
                    let st = state.clone();
                    cp_handle.spawn(async move {
                        if let Ok(proxies) = st.store.list_proxies().await {
                            let ids: Vec<String> = proxies.into_iter().map(|p| p.id).collect();
                            let _ = st.start_check_job(ids, pm_checker::CheckTier::Tier1Intel, vec![]);
                        }
                    });
                } else if ev.id == autostart_id {
                    let enabled = item_autostart.is_checked();
                    if let Err(e) = set_autostart(enabled) {
                        warn!(error = %e, "failed to toggle Windows autostart");
                    }
                } else if ev.id == quit_id {
                    info!("Quit requested from Windows tray");
                    shutdown.cancel();
                    return;
                }
            }

            while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = ev
                {
                    let _ = open::that(&ui_url);
                }
            }

            let mut force_status_refresh = false;
            let desired_locale = state.current_locale();
            if desired_locale != active_locale {
                active_locale = desired_locale;
                let tr = strings(active_locale);
                item_open.set_text(tr.open_ui);
                item_check.set_text(tr.check_all);
                item_autostart.set_text(tr.autostart);
                item_quit.set_text(tr.quit);
                force_status_refresh = true;
            }

            if force_status_refresh || last_refresh.elapsed() >= Duration::from_secs(5) {
                last_refresh = Instant::now();
                if let Ok(sum) = cp_handle.block_on(state.compute_summary()) {
                    let label = format_status_line(
                        active_locale,
                        sum.active_proxies,
                        sum.degraded_proxies,
                        sum.active_tunnels,
                    );
                    item_status.set_text(&label);
                    let _ = tray.set_tooltip(Some(format!("proxy-manager — {}", label)));
                    if sum.dead_or_payment_proxies > 0 {
                        let _ = tray.set_icon(Some(crit_icon.clone()));
                    } else if sum.degraded_proxies > 0 || sum.unacknowledged_alerts > 0 {
                        let _ = tray.set_icon(Some(warn_icon.clone()));
                    } else {
                        let _ = tray.set_icon(Some(normal_icon.clone()));
                    }
                }
            }

            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn make_prism_tray_icon(badge: TrayBadge) -> Icon {
        let size = 32u32;
        let rgba = render_prism_rgba(size, true, badge);
        Icon::from_rgba(rgba, size, size).expect("valid Prism Switch RGBA tray icon")
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn is_autostart_enabled() -> bool {
        unsafe {
            let mut hkey = std::ptr::null_mut();
            let subkey = to_wide(AUTOSTART_KEY);
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
                return false;
            }
            let val_name = to_wide(AUTOSTART_VALUE);
            let mut size = 0u32;
            let status = RegQueryValueExW(
                hkey,
                val_name.as_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut size,
            );
            RegCloseKey(hkey);
            status == 0 && size > 0
        }
    }

    fn set_autostart(enable: bool) -> anyhow::Result<()> {
        let exe = std::env::current_exe()?;
        let cmd = format!("\"{}\"", exe.display());
        unsafe {
            let mut hkey = std::ptr::null_mut();
            let subkey = to_wide(AUTOSTART_KEY);
            let open_res =
                RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_WRITE, &mut hkey);
            if open_res != 0 {
                anyhow::bail!("RegOpenKeyExW failed with code {open_res}");
            }
            let val_name = to_wide(AUTOSTART_VALUE);
            let res = if enable {
                let wide_cmd = to_wide(&cmd);
                RegSetValueExW(
                    hkey,
                    val_name.as_ptr(),
                    0,
                    REG_SZ,
                    wide_cmd.as_ptr() as *const u8,
                    (wide_cmd.len() * 2) as u32,
                )
            } else {
                RegDeleteValueW(hkey, val_name.as_ptr())
            };
            RegCloseKey(hkey);
            if res != 0 && enable {
                anyhow::bail!("RegSetValueExW failed with code {res}");
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
pub mod platform {
    use crate::icon::{TrayBadge, render_prism_rgba};
    use crate::state::AppState;
    use tokio::runtime::Handle;
    use tokio_util::sync::CancellationToken;

    pub fn run_tray_loop(_state: AppState, cp_handle: Handle, shutdown: CancellationToken) {
        cp_handle.block_on(shutdown.cancelled());
    }
}
