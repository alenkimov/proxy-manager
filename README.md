<div align="center">

<p><strong>English</strong> &nbsp;·&nbsp; <a href="README.ru.md">Русский</a></p>

<img src="docs/assets/logo.svg" width="76" height="76" alt="proxy-manager" />

<h1>proxy-manager</h1>

<p>
  <strong>Sub-millisecond multi-project L4 proxy router, antidetect-grade checker, and sticky slot allocator.</strong><br />
  Single 11 MB Rust binary with embedded Web UI, lock-free <code>ArcSwap</code> routing, and zero TLS termination.
</p>

<p>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-2ea043?style=flat-square" alt="MIT License" /></a>
  <img src="https://img.shields.io/badge/rust-edition%202024-f74c00?style=flat-square&logo=rust&logoColor=white" alt="Rust Edition 2024" />
  <img src="https://img.shields.io/badge/protocols-HTTP%20CONNECT%20%2B%20SOCKS5-0969da?style=flat-square" alt="HTTP CONNECT + SOCKS5" />
  <img src="https://img.shields.io/badge/binary-11.0%20MB%20single%20exe-30363d?style=flat-square" alt="11.0 MB single binary" />
</p>

<p>
  <a href="#deploy-in-1-copy-paste-ai-agent">Agent Quick Start</a> &nbsp;·&nbsp;
  <a href="#manual-quick-start">Manual Setup</a> &nbsp;·&nbsp;
  <a href="#architecture">Architecture</a> &nbsp;·&nbsp;
  <a href="#web-ui">Web UI</a> &nbsp;·&nbsp;
  <a href="#benchmarks">Benchmarks</a> &nbsp;·&nbsp;
  <a href="docs/configuration.md">Configuration</a> &nbsp;·&nbsp;
  <a href="docs/api.md">REST API</a>
</p>

<img src="docs/assets/hero-proxies.webp" width="100%" alt="proxy-manager Web UI showing proxy table, right Peek Inspector drawer with ShardX TCP/p0f OS fingerprint selector, and floating Bulk Action Dock" />

</div>

<table align="center">
  <tr>
    <td align="center" valign="top" width="25%"><h3>+38 µs</h3>p50 warm L4 overhead<br /><sub>90 µs p50 · 126 µs p99 SLO</sub></td>
    <td align="center" valign="top" width="25%"><h3>0</h3>TLS termination<br /><sub><code>curl_cffi</code> JA4 &amp; MTProto intact</sub></td>
    <td align="center" valign="top" width="25%"><h3>11.0 MB</h3>single binary + Web UI<br /><sub>no Node, Python, or external DB</sub></td>
    <td align="center" valign="top" width="25%"><h3>5.8 MB</h3>idle private RAM<br /><sub>~47 KiB per active tunnel</sub></td>
  </tr>
</table>

`proxy-manager` centralizes upstream HTTP/SOCKS5 proxies across multiple backend bots, scrapers, and automation workers (`curl_cffi`, `httpx`, `reqwest`, `kurigram`/`pyrogram`, WebSocket, Telegram MTProto). Client projects connect through sticky slot credentials (`slot_id:slot_token`) on a single local port — never touching raw upstream proxy passwords and never requiring restarts when an upstream fails or gets hot-swapped.

---

## Deploy in 1 Copy-Paste (AI Agent)

Paste this prompt into **Claude Code**, **Cursor**, **Codex**, or **Antigravity** to deploy `proxy-manager` on Windows, Linux, or Docker, verify both planes, and optionally wire your first client project:

```text
Deploy proxy-manager (https://github.com/alenkimov/proxy-manager) on this machine and verify it is ready.

1. Detect my environment and choose the cleanest deployment mode (ask only if ambiguous):
   - Windows desktop (default): clone repo, build embedded UI (`cd ui && npm ci && npm run build`) and release binary (`cargo build --release --bin proxy-manager`), then launch `.\target\release\proxy-manager.exe --open-ui` (runs in Windows System Tray with persistent data in `%LOCALAPPDATA%\proxy-manager` or `--data-dir ./data`).
   - Linux server (single binary): build UI + `cargo build --release --bin proxy-manager`, then run `PM_BIND_PROXY=127.0.0.1:1080 PM_BIND_UI=127.0.0.1:8090 ./target/release/proxy-manager --headless --data-dir ./data` (offer a systemd unit if appropriate).
   - Docker: run `docker compose up -d --build` (bridge mode exposes `127.0.0.1:1080` and `127.0.0.1:8090` on host, and `proxy-manager:1080` inside the Docker network). If I need minimum Linux loopback latency, switch `docker-compose.yml` to `network_mode: host` with `PM_BIND_PROXY=127.0.0.1:1080` and `PM_BIND_UI=127.0.0.1:8090` (never expose `:8090` publicly).

2. Verify both planes after startup:
   - Control Plane: `curl -fsS http://127.0.0.1:8090/healthz` must return `{"status":"ok", ...}`.
   - Data Plane: verify `127.0.0.1:1080` is listening (responds `407` to an unauthenticated HTTP CONNECT probe).

3. Ask if I want to connect a client project right now (`curl_cffi`, `httpx`, `reqwest`, or `kurigram`/`pyrogram`). If yes:
   - Help me import at least one proxy via `http://127.0.0.1:8090` or `POST /api/v1/proxies/import`.
   - Create a project (`POST /api/v1/projects`) and allocate a sticky slot (`POST /api/v1/slots/ensure`), then wire `slot.http_proxy_url` (for `curl_cffi`/`httpx`/`reqwest`) or `slot.socks5_proxy_url` (for `kurigram`/`pyrogram` SOCKS5) without storing raw upstream proxy passwords in client code.
```

---

## Manual Quick Start

### Windows (Single Binary + System Tray)
```powershell
cd ui; npm ci; npm run build; cd ..
cargo build --release --bin proxy-manager
.\target\release\proxy-manager.exe --open-ui
```

### Docker Compose (Bridge or Linux Host Networking)
```bash
docker compose up -d --build
```
- **Bridge mode (default):** host processes use `127.0.0.1:1080` (Data Plane) and `http://127.0.0.1:8090` (Web UI / API); containers in the same Docker network use `proxy-manager:1080`.
- **Linux `network_mode: host`:** comment out `ports:` and uncomment `network_mode: host` in [`docker-compose.yml`](docker-compose.yml), and set `PM_BIND_PROXY=127.0.0.1:1080` and `PM_BIND_UI=127.0.0.1:8090`.

### Linux (Single Headless Binary)
```bash
cd ui && npm ci && npm run build && cd ..
cargo build --release --bin proxy-manager
PM_BIND_PROXY=127.0.0.1:1080 PM_BIND_UI=127.0.0.1:8090 ./target/release/proxy-manager --headless --data-dir ./data
```

### Connect Any Client
```python
# curl_cffi (HTTP CONNECT — original JA3/JA4/HTTP2 impersonation untouched)
proxies = {"https": "http://<slot_id>:<slot_token>@127.0.0.1:1080"}

# httpx / reqwest (HTTP CONNECT or SOCKS5h)
proxy_url = "http://<slot_id>:<slot_token>@127.0.0.1:1080"  # or socks5h://...

# kurigram / pyrogram (Telegram MTProto over SOCKS5 — zero upstream password in logs)
proxy = {"scheme": "socks5", "hostname": "127.0.0.1", "port": 1080, "username": "<slot_id>", "password": "<slot_token>"}
```

### Need Proxies?
`proxy-manager` works with any standard HTTP/SOCKS5 proxy provider. If you want native API sync (auto-import, exact expiry dates, wallet balance alerts, and TCP/p0f OS fingerprint switching), it ships with built-in [**ShardX**](https://shardx.com?ref=3346) integration *(referral link — supports the project)*.

> [!NOTE]
> The Control Plane (`:8090`) has no built-in authentication middleware and binds to `127.0.0.1:8090` by default. Keep it on localhost, a private Docker network, or behind an authenticated reverse proxy / VPN.

---

## Architecture

`proxy-manager` runs **two strictly isolated Tokio runtimes** inside one binary so heavy bulk checks, feed updates, or SQLite writes in the Control Plane never add scheduling jitter to active Data Plane tunnels.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/architecture-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/architecture-light.svg" />
    <img src="docs/assets/architecture-dark.svg" width="100%" alt="proxy-manager architecture diagram separating Data Plane (:1080) and Control Plane (:8090)" />
  </picture>
</p>

- **Lock-free hot path (`pm-dataplane`):** Every incoming connection on `:1080` peeks 1 byte (`0x05` → SOCKS5 RFC 1928/1929; otherwise HTTP `CONNECT` / plain HTTP), verifies the slot token via constant-time BLAKE3, reads an immutable `ArcSwap<RoutingSnapshot>`, and relays bytes with `copy_bidirectional_with_sizes` (`16 KiB` buffers) — zero mutexes and zero database calls.
- **Atomic hot-swap & surgical cancellation:** Control Plane compiles a new `RoutingSnapshot` and swaps the pointer atomically via `ArcSwap::store`. `ActiveTunnelRegistry` cancels only the affected slot, proxy, or `(proxy, domain)` pair so unrelated domains stay connected.
- **Non-blocking feedback loop:** Upstream dial failures, pre-flight failovers, and closed-tunnel byte totals flow back to the Control Plane over a bounded `mpsc::try_send` channel (capacity `4,096`).

---

## Capabilities

| Layer | What Ships in the Codebase |
| :--- | :--- |
| **L4 Data Plane (`:1080`)** | Single-port mixed `HTTP CONNECT`, plain HTTP, and `SOCKS5` listener; pure TCP passthrough with zero TLS termination; transparent cross-protocol translation (e.g. SOCKS5 client → HTTP upstream); pre-flight failover on `402` / `407` / TCP error / timeout before `200 Established` (up to 3 candidates, 4 s per attempt); 1-click hot-swap; pre-connect Telegram MTProto DC CIDR classifier (9 CIDRs) + read-only 20 ms TLS SNI peek on raw IPv4 `:443`. |
| **Multi-Project `SlotAllocator`** | Sticky `1..N` per-domain account quotas (`s_<project>_<ulid>`); safe cross-project reuse of a single proxy when target domains are disjoint; hard collision protection on `exclusive_domains`; per-domain bans & `slot_domain_overrides` (pausing one domain without touching others); `shared_by_domain` vs `exclusive_proxy` isolation; multi-factor ranking (domain overlap → EWMA latency → IP purity → `/24` & ASN diversity → expiry headroom); 1-click `swap-all` evacuation with `dry_run` preview; stateless `pool.<tag>.<project>` round-robin selector. |
| **Checker & Offline IP Intel** | Tier 0–3 async checker (`--check-concurrency`, default 32, max 64): **Tier 0** L4 `CONNECT` / SOCKS5 `ATYP=0x03` probe (`6 s` step / `12 s` deadline, auto-detects `402`); **Tier 1** Exit IP + Geo/ASN + `< 1 µs` offline enrichment via `mmap` MaxMind GeoLite2 (`City`/`ASN`), `stamparm/ipsum`, and `X4BNet/lists_vpn`; **Tier 2** direct passive `ipapi.is` fraud scoring (never routed through the proxy); **Tier 3** proxied per-domain HTTPS probes. Virtualized `ProxyBulkEditor` parses mixed antidetect formats with RFC 3986 encoding and per-session BLAKE3 deduplication. |
| **Mobile Rotation & ShardX Cloud** | Mobile webhook IP rotation with cooldown enforcement, DNS-resolving SSRF guard (blocks loopback, link-local / cloud metadata `169.254/16`, RFC 1918, CGNAT, and IPv6 ULA unless `--allow-private-rotation` is set), and 8×3 s exit-IP change polling. Built-in [**ShardX Cloud API**](https://shardx.com?ref=3346) sync: hourly DC/ISP order & proxy sync, wallet balance & 72 h due-renewal low-balance alerting, residential traffic bars, order renew (`Idempotency-Key`) & auto-renewal toggles, per-IP `del-np`, and TCP/p0f OS fingerprint switching (`win11` / `win10` / `macos` / `ios` / `android` / `linux`). |
| **Vault, Telemetry & Operations** | AES-256-GCM `SecretVault` at rest (`PM_MASTER_KEY` or auto-generated `0600` `master.key`) — `GET` routes and logs never expose plaintext passwords, rotation URLs, or API keys; explicit audited reveal & opt-in direct lease (`allow_direct_credentials`). Async batch L7 telemetry (`POST /api/v1/telemetry/events`) coalesced into 1 SQLite WAL transaction (`403` ×3 → 15 min ban, `429` ×5 → 10 min ban). Health & Alerts with 24 h Ack snooze, Ack-All, and auto-resolve. Built-in EN/RU AI Integration Prompt generator, instant EN/RU switching across Web UI + backend alerts + Windows System Tray (with autostart & live status badge). |

---

## Web UI

Every view is embedded inside the single binary via `rust-embed`, receives live updates over SSE (`/api/v1/events`) with `requestAnimationFrame` batching, and follows your OS color scheme automatically.

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/assets/bulk-editor.webp" alt="Bulk import proxy editor with syntax highlighting and deduplication" /><br />
      <strong>Bulk Import Editor</strong><br />
      Virtualized syntax-highlighted editor supporting mixed HTTP/SOCKS5/colon formats, inline <code>{Label}</code>, rotation URLs, <code>#tags</code>, live duplicate/error detection, and 1-click cleanup.
    </td>
    <td width="50%" valign="top">
      <img src="docs/assets/slots-view.webp" alt="Slots and Projects allocation matrix" /><br />
      <strong>Projects &amp; Sticky Slot Matrix</strong><br />
      Configure per-project <code>exclusive_domains</code> and <code>1..N</code> quotas, inspect active per-domain failover overrides, copy HTTP/SOCKS5 slot URLs, or trigger 1-click hot-swap.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/assets/providers-view.webp" alt="ShardX Cloud API sync and Offline IP Intelligence feeds" /><br />
      <strong><a href="https://shardx.com?ref=3346">ShardX Cloud</a> &amp; Offline Intel</strong><br />
      Track wallet balance, 72 h auto-renewals, residential traffic quotas, and order status alongside local <code>&lt; 1 µs</code> <code>ipsum</code>, <code>X4BNet</code>, and MaxMind MMDB feeds.
    </td>
    <td width="50%" valign="top">
      <img src="docs/assets/health-alerts.webp" alt="Health, Alerts, and per-domain health matrix" /><br />
      <strong>Health, Alerts &amp; Per-Domain Matrix</strong><br />
      Actionable alerts for <code>402</code>, domain pauses, and expiring proxies with auto-resolve and 1-click Unban, paired with per-domain <code>L4 / 403 / 429 / 200</code> counters and EWMA latency.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/assets/integration-view.webp" alt="Built-in AI Agent Integration Prompt generator" /><br />
      <strong>Built-in AI Integration Prompt</strong><br />
      Generates a ready-to-paste EN or RU integration specification tailored for your bots (with toggles for background L7 telemetry and raw-proxy migration).
    </td>
    <td width="50%" valign="top">
      <img src="docs/assets/settings-view.webp" alt="Settings view with live EN/RU switcher" /><br />
      <strong>Live EN / RU &amp; Display Preferences</strong><br />
      Switch interface language live across the Web UI, backend alerts/errors, and native Windows system tray menu without restarting the service.
    </td>
  </tr>
</table>

---

## Benchmarks

Measured against the production release binary (`proxy-manager.exe`, `opt-level = 3`, `lto = "thin"`, `11.0 MB`) on an isolated `--headless --data-dir` instance.

**Test bench:** Intel Core i9-10900KF (10C/20T @ 3.70 GHz), 64 GB RAM, Windows x64 loopback (`127.0.0.1`), Rust `1.100.0`. Warm RTT tests send 2,000 × 128 B echo round-trips (`TCP_NODELAY`) after 100 warmup iterations; throughput streams 256 MB (single) and 512 MB (4× parallel) in 64 KiB chunks; memory is sampled via Win32 `GetProcessMemoryInfo`.

### Latency & Throughput (`pm-dataplane`)

| Benchmark | Path | p50 | p95 | p99 | Delta / Notes |
| :--- | :--- | :---: | :---: | :---: | :--- |
| **Warm tunnel RTT** (128 B, 2,000 samples) | Direct → mock upstream | `69 µs` | `91 µs` | `122 µs` | baseline |
| **Warm tunnel RTT** (128 B, 2,000 samples) | **HTTP CONNECT via Data Plane** | **`107 µs`** | **`148 µs`** | **`196 µs`** | **`+38 µs`** p50 (`0.04 ms`) |
| **Warm tunnel RTT** (128 B, 2,000 samples) | **SOCKS5 → HTTP via Data Plane** | **`108 µs`** | **`157 µs`** | **`197 µs`** | **`+39 µs`** p50 (`0.04 ms`) |
| **Warm tunnel RTT** (built-in release Tokio SLO) | **HTTP CONNECT via Data Plane** | **`90 µs`** | — | **`126 µs`** | `< 0.1 ms` total (500 samples) |
| **Cold CONNECT handshake** (Win loopback\*) | Direct → mock upstream | `914 µs` | `1,182 µs` | `1,387 µs` | baseline (200 connects) |
| **Cold CONNECT handshake** (Win loopback\*) | **HTTP CONNECT via Data Plane** | **`1,831 µs`** | — | — | `+0.92 ms` (1 loopback hop + BLAKE3) |
| **Single-stream L4 throughput** (256 MB) | **HTTP CONNECT via Data Plane** | **`104–124 MB/s`** | — | — | `0.83–1.00 Gbps` (direct: `137.9 MB/s`) |
| **4-stream parallel throughput** (512 MB) | **HTTP CONNECT via Data Plane** | **`171–174 MB/s`** | — | — | `1.39 Gbps` (peak `344 MB/s`) |

### Memory & Binary Footprint

| State | Private Bytes | Working Set | Notes |
| :--- | :---: | :---: | :--- |
| **Idle process** (SQLite WAL + `RoutingSnapshot` + embedded UI) | **`5.8 MB`** | `20.6 MB` | Full Control Plane + Data Plane |
| **100 concurrent active tunnels** (`/healthz` verified) | **`10.5 MB`** | `25.1 MB` | **`~47 KiB` private RAM per tunnel** (`2 × 16 KiB` buffers + task) |
| **Release binary (`proxy-manager.exe`)** | — | **`11.0 MB`** | Includes compressed React 19 / Vite 6 Web UI |

*\*Note: Windows loopback `TcpStream::connect()` has a ~0.9 ms baseline handshake tax; Linux loopback (`network_mode: host`) reduces cold-connect overhead substantially.*

Run the built-in release test suite and latency SLO locally:
```bash
cargo test --workspace --release -- --nocapture
```

---

## Configuration & Documentation

| Variable | CLI Flag | Default | Purpose |
| :--- | :--- | :--- | :--- |
| `PM_BIND_PROXY` | `--bind-proxy` | `127.0.0.1:1080` | Data Plane mixed `HTTP CONNECT` / `SOCKS5` bind address |
| `PM_BIND_UI` | `--bind-ui` | `127.0.0.1:8090` | Control Plane REST API + embedded Web UI bind address |
| `PM_DATA_DIR` | `--data-dir` | Auto (`%LOCALAPPDATA%` / `./data`) | SQLite WAL DB, `master.key`, and offline feeds directory |
| `PM_HEADLESS` | `--headless` | `false` | Disable Windows tray icon (Linux/Docker always headless) |
| `PM_MASTER_KEY` | *(env only)* | `<data_dir>/master.key` | Optional 64-hex or 32-byte Base64 AES-256-GCM master key |
| `PM_CHECK_CONCURRENCY` | `--check-concurrency` | `32` | Max concurrent bulk check workers (`1..=64`) |

Full references:
- **[Configuration, Deployment & Security](docs/configuration.md)** — all flags/env vars, `systemd` unit, Docker `bridge` vs `host`, SSRF guard rules, offline MaxMind setup, and building from source.
- **[Control Plane REST API & Client Wiring](docs/api.md)** — all 31 API endpoints, SSE events, `SlotAllocator` payload schemas, batch L7 telemetry rules, and client code snippets.

---

## Acknowledgments & Sources

All code in this repository is written from scratch under the **MIT License** (with zero GPL/AGPL dependencies). The architecture, network checker, and UX draw inspiration from specifications, patterns, and open-source tools from the following projects:

### Architectural Patterns & UX
- **[ProxyShard/ShardBrowser](https://github.com/ProxyShard/ShardBrowser)** (MIT) — honest L4 `CONNECT ATYP=0x03` probing with dual `6 s / 12 s` timeouts, residential session deduplication by `(protocol, host, port, user, pass)`, strict RFC 3986 `userinfo` encoding, mobile IP rotation polling (extended with DNS SSRF protection), right Peek drawer, and `requestAnimationFrame` bulk-check batching.
- **[Octo Browser](https://docs.octobrowser.net/)** and **[Dolphin Anty](https://docs.dolphin-anty.com/)** — proxy table ergonomics, customizable columns, and floating bottom Bulk Action Dock patterns.
- **[monosans/proxy-scraper-checker](https://github.com/monosans/proxy-scraper-checker)** (MIT) — high-concurrency async checking architecture and offline GeoIP/ASN enrichment via `mmap` `maxminddb`.
- **[go-gost/gost](https://github.com/go-gost/gost)** (MIT) — atomic immutable hot-swap routing table pattern.
- **[shadowsocks/shadowsocks-rust](https://github.com/shadowsocks/shadowsocks-rust)** (MIT) and **[plabayo/rama](https://github.com/plabayo/rama)** (MIT / Apache-2.0) — references for SOCKS5 (RFC 1928/1929), HTTP `CONNECT`, and read-only TLS SNI peeking on `tokio`.

### Offline IP Purity & GeoIP Feeds
- **[stamparm/ipsum](https://github.com/stamparm/ipsum)** (Unlicense) — daily scored feed of suspicious/compromised IPv4 addresses.
- **[X4BNet/lists_vpn](https://github.com/X4BNet/lists_vpn)** — datacenter and VPN provider CIDR lists.
- **[oschwald/maxminddb-rust](https://github.com/oschwald/maxminddb-rust)** (ISC) — offline `mmap` reader for MaxMind GeoLite2 (`City` / `ASN`) databases.

## License

Licensed under the [MIT License](LICENSE).
