# Control Plane REST API & Client Integration

The Control Plane listens on `PM_BIND_UI` (default `http://127.0.0.1:8090`). All API endpoints live under `/api/v1` (except `/healthz`), exchange JSON, and never expose plaintext proxy credentials on `GET` routes.

> [!TIP]
> When calling the Control Plane API from a client project that also sets `HTTP_PROXY` / `HTTPS_PROXY`, always disable proxy inheritance on your Control Plane HTTP client (`trust_env=False` in `httpx`/`aiohttp`, `.no_proxy()` in `reqwest`) to prevent proxy loops.

---

## Complete Endpoint Reference

### Health, Version, Releases & Live Events
| Method & Path | Description |
| :--- | :--- |
| `GET /api/health` / `GET /health` | Standard health check returning `ok`, `status` (`healthy \| degraded \| unhealthy`), `service`, `version`, `uptime_sec`, and `checks` (`db`, `dataplane`, `feeds`). Returns `503` if SQLite is unreachable. |
| `GET /api/version` | Build metadata (`app`, `version` in CalVer `YYYY.M.N`, `git_sha`, `built_at`, `contract_version`, `modules`). |
| `GET /api/releases/latest` | Standard release manifest (`version`, `urgency`, `release_notes_ru`, `release_notes_en`, `technical_notes`, `platforms`); supports `GET` and `HEAD`. |
| `GET /healthz` | Legacy liveness probe returning `status`, `proxy_bind`, `snapshot_version`, `active_tunnels`. |
| `GET /api/v1/summary` | Dashboard metrics (`DashboardSummary`), offline feed counts (`FeedsStatus`), `proxy_bind`, `ui_url`, and active `locale`. |
| `GET /api/v1/events` | Server-Sent Events (SSE) stream emitting `check_progress`, `snapshot_updated`, `alert_created`, and `data_changed`. |
| `GET /api/v1/activity?limit=100` | Audit & activity log (`limit` clamped `1..=500`; DB retains latest 2,000 events). |
| `GET /api/v1/tags` | Distinct proxy pool tags across all proxies. |

### Proxies, Bulk Import, Checking & Mobile Rotation
| Method & Path | Description |
| :--- | :--- |
| `GET /api/v1/proxies` | List all proxies (`ProxyView`, including `intel` and `domain_health`, without plaintext secrets). |
| `POST /api/v1/proxies/import` | Parse & import bulk proxies (`raw`, `default_protocol`, `default_kind`, `default_tags`, `max_slots`, `expires_at`, `dry_run`, `auto_check`). |
| `POST /api/v1/proxies/check` | Start deduplicated async bulk check (`proxy_ids` empty = all, `tier`: `tier0_liveness` \| `tier1_intel` \| `tier2_fraud` \| `tier3_domains`, `domains`). |
| `PATCH /api/v1/proxies/{id}` | Update `label`, `kind`, `max_slots`, `expires_at`, `status`, `notes`, `tags`, `rotation_url`, `rotation_cooldown_sec`. |
| `DELETE /api/v1/proxies/{id}` | Cancel active tunnels on this proxy, delete from DB, and hot-swap `RoutingSnapshot`. |
| `POST /api/v1/proxies/{id}/reveal` | Explicitly decrypt & return credentials/rotation URL (audited as `secret_revealed`). |
| `POST /api/v1/proxies/{id}/rotate` | Trigger SSRF-validated mobile IP rotation, poll exit IP up to 8×3 s, and run Tier 1 re-check. |
| `POST /api/v1/proxies/{id}/swap-all` | Evacuate all slots bound to this proxy (`dry_run: true` previews evacuation plan; `false` swaps & cancels tunnels). |
| `POST /api/v1/proxies/{id}/domains/{domain}/ban` | Ban proxy on a single domain (`ttl_minutes`, `reason`); cancels **only** tunnels on `(proxy_id, domain)` and reconciles affected slots. |
| `POST /api/v1/proxies/{id}/domains/{domain}/unban` | Lift domain ban and auto-resolve matching `domain_banned` alerts. |
| `POST /api/v1/proxies/{id}/shardx/del-np` | Toggle ShardX `del-np` ("do not renew this IP") flag (`{"value": true|false}`). |
| `POST /api/v1/proxies/{id}/shardx/signature` | Set ShardX TCP/p0f OS fingerprint (`win11`, `win10`, `macos`, `ios`, `android`, `linux`). |

### Projects & Sticky Slots (`SlotAllocator`)
| Method & Path | Description |
| :--- | :--- |
| `GET /api/v1/projects` | List registered projects with slot counts and domain isolation rules. |
| `POST /api/v1/projects` | Create project (`slug`, `name`, `declared_domains`, `exclusive_domains`, `default_max_accounts_per_proxy`, `allow_direct_credentials`). |
| `GET /api/v1/slots` | List all allocated slots with ready-to-use `http_proxy_url` and `socks5_proxy_url`. |
| `POST /api/v1/slots/ensure` | Idempotently allocate or return the sticky slot for `(project, external_identity_id)`. |
| `DELETE /api/v1/slots/{id}` | Cancel active tunnels on slot, delete slot, and reload snapshot. |
| `POST /api/v1/slots/{id}/swap` | 1-click hot-swap slot to `target_proxy_id` (or best ranked replacement) with optional `cancel_active_tunnels` (default `false`, `DrainNewOnly`). |
| `POST /api/v1/slots/{id}/lease` | Optional direct upstream credential escape hatch (`403` unless `project.allow_direct_credentials == true`; 300 s TTL). |

### Telemetry, Alerts, Providers & Settings
| Method & Path | Description |
| :--- | :--- |
| `POST /api/v1/telemetry/events` | Non-blocking batch L7 telemetry ingestion (`{"events": [{slot_id, domain, status_code, latency_ms}]}`); coalesced into 1 SQLite tx. |
| `GET /api/v1/alerts?only_unacked=true` | List up to 200 alerts (with structured i18n `message_code` + `message_params`). |
| `POST /api/v1/alerts/{id}/ack` | Acknowledge single alert (24 h snooze against identical reopen). |
| `POST /api/v1/alerts/ack-all` | Acknowledge all open alerts. |
| `GET /api/v1/feeds/status` | Offline feed counts (`ipsum`, `X4BNet` VPN/DC CIDRs) and MaxMind MMDB load status. |
| `POST /api/v1/feeds/refresh` | Download latest `ipsum` & `X4BNet` feeds and recompute offline purity scores across all proxies. |
| `GET /api/v1/providers` | List configured providers (`ProviderView`, no API keys). |
| `POST /api/v1/providers/shardx` | Verify [ShardX](https://shardx.com?ref=3346) API key against `/user/api/me`, encrypt at rest, and optionally sync immediately. |
| `DELETE /api/v1/providers/{id}` | Disconnect provider (keeps existing proxies locally, clears provider metadata). |
| `POST /api/v1/providers/{id}/sync` | Sync active/on-hold orders, proxies, wallet balance, and residential traffic from ShardX. |
| `POST /api/v1/providers/{id}/shardx/orders/{order_id}/auto-renewal` | Toggle auto-renewal on a ShardX DC/ISP order. |
| `POST /api/v1/providers/{id}/shardx/orders/{order_id}/renew` | Renew an on-hold ShardX order (uses `Idempotency-Key`) and re-sync. |
| `GET /api/v1/settings/locale` / `PUT /api/v1/settings/locale` | Get or update live UI + Windows tray locale (`"en"` or `"ru"`). |

---

## Core API Workflow Example

### 1. Register a Project & Ensure a Sticky Slot
```bash
# Create project (once)
curl -fsS -X POST http://127.0.0.1:8090/api/v1/projects \
  -H 'Content-Type: application/json' \
  -d '{
    "slug": "price-monitor",
    "name": "Price Monitor",
    "declared_domains": ["store.example.com", "api.shop-demo.test"],
    "exclusive_domains": ["store.example.com"],
    "default_max_accounts_per_proxy": 2
  }'

# Idempotently allocate a sticky slot for worker/account identity
curl -fsS -X POST http://127.0.0.1:8090/api/v1/slots/ensure \
  -H 'Content-Type: application/json' \
  -d '{
    "project": "price-monitor",
    "external_identity_id": "worker:eu-01",
    "label": "EU Price Worker #1",
    "required_tags": ["eu-isp"],
    "target_domains": ["store.example.com", "api.shop-demo.test"],
    "isolation_mode": "shared_by_domain",
    "failover_mode": "per_domain"
  }'
```

The response includes `slot.id`, `slot.http_proxy_url`, and `slot.socks5_proxy_url`. Pass that URL directly to your HTTP/SOCKS5 client — if you hot-swap the slot later or a pre-flight failover triggers, the URL never changes and your worker needs zero restart.

### 2. Report Background L7 Telemetry (Optional)
Because the Data Plane never terminates TLS, reporting L7 HTTP status codes (`200`, `402`, `403`, `429`) enables automatic per-domain health tracking and failover:

```bash
curl -fsS -X POST http://127.0.0.1:8090/api/v1/telemetry/events \
  -H 'Content-Type: application/json' \
  -d '{
    "events": [
      {"slot_id": "s_price-monitor_01...", "domain": "store.example.com", "status_code": 200, "latency_ms": 142},
      {"slot_id": "s_price-monitor_01...", "domain": "store.example.com", "status_code": 403, "latency_ms": 95}
    ]
  }'
```

Automatic rules applied in a single SQLite transaction:
- **`200..=399`**: resets failure streak, updates EWMA latency (`α = 0.25`), auto-resolves `domain_banned` alerts.
- **`402`**: marks proxy `payment_required`, bans domain, creates critical alert.
- **`403` (×3 streak)**: pauses `(proxy, domain)` for **15 min** and writes a `slot_domain_override` to a backup proxy (other domains on that proxy remain untouched).
- **`429` (×5 streak)**: pauses `(proxy, domain)` for **10 min** and fails over that domain.

### 3. Stateless Dynamic Tag Pools
When sticky per-account affinity is not needed, connect directly with username `pool.<tag>.<project>` on Data Plane `:1080` to round-robin across all healthy, non-banned proxies carrying `<tag>`. Pass `PM_POOL_TOKEN` (if configured) or a valid slot token for `<project>` as the password (empty or mismatched passwords are rejected).

---

## Client Wiring Snippets

### Python — `curl_cffi` (TLS Fingerprint Preserved)
```python
from curl_cffi import requests

r = requests.get(
    "https://store.example.com/api/items",
    impersonate="chrome131",
    proxies={"https": slot["http_proxy_url"], "http": slot["http_proxy_url"]},
)
```

### Python — `httpx`
```python
import httpx

async with httpx.AsyncClient(proxy=slot["http_proxy_url"]) as client:
    r = await client.get("https://api.shop-demo.test/v1/status")
```

### Python — `kurigram` / `pyrogram` (Telegram MTProto over SOCKS5)
```python
from urllib.parse import urlparse

u = urlparse(slot["socks5_proxy_url"])
proxy = {
    "scheme": "socks5",
    "hostname": u.hostname,
    "port": u.port,
    "username": u.username,
    "password": u.password,
}
```

### Rust — `reqwest`
```rust
let client = reqwest::Client::builder()
    .proxy(reqwest::Proxy::all(&slot.http_proxy_url)?) // or socks5h://
    .build()?;
```
