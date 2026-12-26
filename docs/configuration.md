# Configuration, Deployment & Security Reference

`proxy-manager` compiles into a single self-contained Rust binary with the React Web UI embedded via `rust-embed`. All settings can be supplied either as CLI flags or as `PM_*` environment variables (flags take precedence over environment variables).

---

## CLI Flags & Environment Variables

| CLI Flag | Environment Variable | Default | Description |
| :--- | :--- | :--- | :--- |
| `--bind-proxy <ADDR>` | `PM_BIND_PROXY` | `127.0.0.1:1080` | Listen address for the single-port mixed `HTTP CONNECT` / `SOCKS5` Data Plane. |
| `--advertised-proxy-addr <HOST:PORT>` | `PM_ADVERTISED_PROXY_ADDR` | Derived from `PM_BIND_PROXY` | External `host:port` advertised in slot URLs (`http_proxy_url` / `socks5_proxy_url`) and Web UI — useful behind Docker port mappings (e.g. `127.0.0.1:8080`). |
| `--bind-ui <ADDR>` | `PM_BIND_UI` | `127.0.0.1:8090` | Listen address for the Control Plane REST API, SSE stream, and embedded Web UI. |
| `--data-dir <PATH>` | `PM_DATA_DIR` | Auto-resolved\* | Directory for `proxy_manager.db` (SQLite WAL), `master.key`, `feeds/`, and Windows GUI log. |
| `--headless` | `PM_HEADLESS` | `false` | Run without the Windows system tray icon. Non-Windows builds always run headless. |
| `--open-ui` | `PM_OPEN_UI` | `false` | Open the Web UI in the default browser on startup. |
| `--allow-private-rotation` | `PM_ALLOW_PRIVATE_ROTATION` | `false` | Allow mobile rotation webhook URLs resolving to RFC 1918 (`10/8`, `172.16/12`, `192.168/16`), CGNAT (`100.64/10`), or IPv6 ULA (`fc00::/7`) — e.g. a local 4G dongle. |
| `--check-concurrency <N>` | `PM_CHECK_CONCURRENCY` | `32` | Maximum concurrent proxy check workers during bulk checks (clamped `1..=64`). |
| `--releases-url <URL>` | `PM_RELEASES_URL` | *(unset)* | Optional URL serving a `latest.json` release manifest for `GET /api/releases/latest` (falls back silently to the embedded changelog manifest). |
| *(env only)* | `PM_MASTER_KEY` | `<data_dir>/master.key` | Optional fixed AES-256-GCM master key (64 hex characters or 32-byte Base64). |
| *(env only)* | `RUST_LOG` | `info,sqlx=warn` | Standard `tracing-subscriber` filter directive (e.g. `debug,pm_dataplane=trace`). |

### \*`--data-dir` Auto-Resolution Order
When neither `--data-dir` nor `PM_DATA_DIR` is specified, `proxy-manager` resolves deterministically without depending on the current working directory (and never creates `data/` inside Cargo `target/debug` or `target/release`):
1. If running from a Cargo `target/` build directory, `<workspace_root>/data` — if `proxy_manager.db` already exists there.
2. Otherwise (standalone installed binary), `<executable_dir>/data` — if `proxy_manager.db` already exists there.
3. `%LOCALAPPDATA%\proxy-manager` on Windows, or `$XDG_DATA_HOME/proxy-manager` (`~/.local/share/proxy-manager`) on Linux/macOS.

---

## Deployment Modes

### 1. Windows Desktop (System Tray)
Release builds on Windows use `windows_subsystem = "windows"` (no console window):
- Launching `proxy-manager.exe` starts the native system tray icon (with live status badge dots and `Active / Degraded / Tunnels` counter).
- Launching a second instance while one is already listening on `PM_BIND_UI` opens the existing Web UI in your browser and exits cleanly.
- Toggle **Start with Windows** from the tray menu to manage `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\ProxyManager`.
- Logs rotate/truncate at 5 MiB in `<data_dir>/proxy-manager.log`.
- Run with `--headless` to keep console stdout/stderr attached instead of the tray loop.

### 2. Linux Single Binary + `systemd`
```bash
PM_BIND_PROXY=127.0.0.1:1080 \
PM_BIND_UI=127.0.0.1:8090 \
./proxy-manager --headless --data-dir /var/lib/proxy-manager
```

Example `/etc/systemd/system/proxy-manager.service`:
```ini
[Unit]
Description=proxy-manager L4 proxy router & control plane
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=proxy-manager
ExecStart=/usr/local/bin/proxy-manager --headless --data-dir /var/lib/proxy-manager
Environment=PM_BIND_PROXY=127.0.0.1:1080
Environment=PM_BIND_UI=127.0.0.1:8090
Environment=RUST_LOG=info,sqlx=warn
Restart=always
RestartSec=2
LimitNOFILE=65536

[Install]
WantedBy=multi-user.target
```

### 3. Docker Compose (`bridge` vs `network_mode: host`)

The included [`docker-compose.yml`](../docker-compose.yml) supports two networking topologies:

- **Option A — Docker Bridge (default):**
  - Exposes `127.0.0.1:1080:1080` and `127.0.0.1:8090:8090` strictly on the host loopback interface.
  - Other containers on the same Docker network connect to `proxy-manager:1080` (Data Plane) and `http://proxy-manager:8090` (Control Plane).
  - Built-in container `HEALTHCHECK` probes `GET http://127.0.0.1:8090/healthz` every 15 s.
- **Option B — Linux Host Networking (lowest loopback latency):**
  - Comment out `ports:` and uncomment `network_mode: host` in `docker-compose.yml`.
  - **Important:** When using `network_mode: host`, change `PM_BIND_PROXY` and `PM_BIND_UI` from `0.0.0.0:*` to `127.0.0.1:1080` and `127.0.0.1:8090` so Control Plane `:8090` is never exposed on public network interfaces.

---

## Security Model & Vault Boundary

> [!IMPORTANT]
> The Control Plane HTTP API (`:8090`) has **no built-in authentication middleware**. Keep `PM_BIND_UI` bound to `127.0.0.1:8090` or an isolated private Docker/VPN network. If remote access is required, place it behind an authenticated reverse proxy or Tailscale/WireGuard tunnel.

### `SecretVault` (AES-256-GCM)
- Encrypts proxy passwords, mobile rotation webhook URLs, provider API keys, and slot tokens at rest with random 12-byte nonces.
- If `PM_MASTER_KEY` is unset, a random 256-bit key is generated on first boot and saved to `<data_dir>/master.key` (`chmod 0600` on Unix).
- **Vault boundary:** No `GET` endpoint or log line ever emits plaintext proxy passwords, rotation URLs, or provider API keys. Explicit secret reveal requires `POST /api/v1/proxies/{id}/reveal` (logged to the `events` audit trail as `secret_revealed`), and direct upstream leasing via `POST /api/v1/slots/{id}/lease` returns `403 Forbidden` unless `allow_direct_credentials` is explicitly enabled on that project.

### Mobile Rotation SSRF Guard
Before calling any rotation webhook (`POST /api/v1/proxies/{id}/rotate`), `pm-checker` enforces:
- Scheme must be `http` or `https`.
- Resolves the target hostname via DNS and validates **every** resolved IP address.
- **Always blocked:** IPv4 loopback (`127.0.0.0/8`), link-local / cloud metadata (`169.254.0.0/16`), unspecified (`0.0.0.0`), multicast (`224.0.0.0/4`); IPv6 loopback (`::1`), unspecified (`::`), multicast (`ff00::/8`), link-local (`fe80::/10`), and IPv4-mapped IPv6 (`::ffff:0:0/96`).
- **Blocked by default** (allowed only with `--allow-private-rotation` / `PM_ALLOW_PRIVATE_ROTATION=true`): RFC 1918 private networks (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`), CGNAT (`100.64.0.0/10`), and IPv6 ULA (`fc00::/7`).
- Enforces per-proxy `rotation_cooldown_sec` (default 60 s) and polls exit IP up to 8 times every 3 s (~24 s max) until the exit IP changes.

---

## Offline IP Intelligence & GeoIP Feeds

Stored under `<data_dir>/feeds/` and queried locally in `< 1 µs` without sending proxy traffic to external APIs:
- **`ipsum.txt`** ([stamparm/ipsum](https://github.com/stamparm/ipsum), Unlicense) — auto-bootstrapped on first launch; entries at threat level ≥ 2 increment `fraud_score`.
- **`x4b_vpn.txt` & `x4b_dc.txt`** ([X4BNet/lists_vpn](https://github.com/X4BNet/lists_vpn)) — auto-bootstrapped on first launch; classifies VPN and datacenter CIDRs offline.
- **`GeoLite2-City.mmdb` & `GeoLite2-ASN.mmdb`** (optional MaxMind databases) — drop into `<data_dir>/feeds/` and restart (or refresh feeds); memory-mapped (`mmap`) via `maxminddb` for zero-copy offline Geo/ASN lookups.

---

## Building from Source & Testing

Requirements: **Rust 1.85+** (Edition 2024) and **Node.js 20+** (for building the embedded Web UI).

```bash
# 1. Build embedded React 19 / Vite 6 Web UI (compiled into ui/dist)
cd ui
npm ci
npm run build
cd ..

# 2. Build optimized single release binary (thin LTO, opt-level 3, stripped)
cargo build --release --bin proxy-manager

# 3. Run all Rust tests + built-in Data Plane latency SLO benchmark
cargo test --workspace --release -- --nocapture

# 4. Run Web UI i18n & parity tests
cd ui && npm test
```
