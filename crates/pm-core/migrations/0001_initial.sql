-- Initial schema for proxy-manager Control Plane (SQLite WAL)

CREATE TABLE IF NOT EXISTS providers (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL UNIQUE,
    kind TEXT NOT NULL DEFAULT 'manual', -- manual | mobile_webhook | api_provider
    config_enc TEXT,
    balance_cache TEXT,
    sync_enabled INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS proxies (
    id TEXT PRIMARY KEY NOT NULL,
    label TEXT NOT NULL DEFAULT '',
    kind TEXT NOT NULL DEFAULT 'static_dc', -- static_dc | static_isp | residential | mobile
    protocol TEXT NOT NULL DEFAULT 'http',  -- http | https | socks5
    host TEXT NOT NULL,
    port INTEGER NOT NULL,
    creds_enc TEXT,                         -- AES-256-GCM JSON {username, password}
    has_auth INTEGER NOT NULL DEFAULT 0,
    endpoint_fingerprint TEXT NOT NULL UNIQUE,
    rotation_url_enc TEXT,                  -- AES-256-GCM string
    has_rotation_url INTEGER NOT NULL DEFAULT 0,
    rotation_cooldown_sec INTEGER NOT NULL DEFAULT 60,
    last_rotated_at TEXT,
    max_slots INTEGER NOT NULL DEFAULT 4,
    expires_at TEXT,
    provider_id TEXT REFERENCES providers(id) ON DELETE SET NULL,
    status TEXT NOT NULL DEFAULT 'active',  -- active | degraded | draining | disabled | expired | payment_required
    notes TEXT NOT NULL DEFAULT '',
    bytes_in INTEGER NOT NULL DEFAULT 0,
    bytes_out INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_proxies_status ON proxies(status);
CREATE INDEX IF NOT EXISTS idx_proxies_expires_at ON proxies(expires_at);

CREATE TABLE IF NOT EXISTS proxy_tags (
    proxy_id TEXT NOT NULL REFERENCES proxies(id) ON DELETE CASCADE,
    tag TEXT NOT NULL,
    PRIMARY KEY (proxy_id, tag)
);

CREATE INDEX IF NOT EXISTS idx_proxy_tags_tag ON proxy_tags(tag);

CREATE TABLE IF NOT EXISTS proxy_intel (
    proxy_id TEXT PRIMARY KEY NOT NULL REFERENCES proxies(id) ON DELETE CASCADE,
    exit_ip TEXT,
    country_code TEXT,
    country_name TEXT,
    city TEXT,
    asn INTEGER,
    asn_org TEXT,
    ip_type TEXT,                           -- isp | hosting | mobile | unknown
    fraud_score INTEGER,                    -- 0..100
    blocklist_hits_json TEXT NOT NULL DEFAULT '[]',
    ping_ms INTEGER,
    connect_ms INTEGER,
    dns_ok INTEGER NOT NULL DEFAULT 0,
    last_error TEXT,
    checked_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS proxy_domain_health (
    proxy_id TEXT NOT NULL REFERENCES proxies(id) ON DELETE CASCADE,
    domain_key TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'healthy',  -- healthy | degraded | banned | half_open
    banned_until TEXT,
    fail_streak INTEGER NOT NULL DEFAULT 0,
    ewma_latency_ms REAL,
    l4_errors_1h INTEGER NOT NULL DEFAULT 0,
    l7_403_1h INTEGER NOT NULL DEFAULT 0,
    l7_429_1h INTEGER NOT NULL DEFAULT 0,
    l7_200_1h INTEGER NOT NULL DEFAULT 0,
    last_error_code TEXT,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (proxy_id, domain_key)
);

CREATE INDEX IF NOT EXISTS idx_pdh_domain_state ON proxy_domain_health(domain_key, state);
CREATE INDEX IF NOT EXISTS idx_pdh_banned_until ON proxy_domain_health(banned_until);

CREATE TABLE IF NOT EXISTS projects (
    id TEXT PRIMARY KEY NOT NULL,
    slug TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    api_key_hash TEXT,
    declared_domains_json TEXT NOT NULL DEFAULT '[]',
    exclusive_domains_json TEXT NOT NULL DEFAULT '[]',
    default_max_accounts_per_proxy INTEGER NOT NULL DEFAULT 1,
    allow_direct_credentials INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS slots (
    id TEXT PRIMARY KEY NOT NULL,           -- RFC 7617 safe: s_<slug>_<ulid>
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    external_identity_id TEXT NOT NULL,     -- e.g. tg:100001, svc:acct_44
    label TEXT NOT NULL DEFAULT '',
    required_tags_json TEXT NOT NULL DEFAULT '[]',
    target_domains_json TEXT NOT NULL DEFAULT '[]',
    isolation_mode TEXT NOT NULL DEFAULT 'shared_by_domain', -- shared_by_domain | exclusive_proxy
    failover_mode TEXT NOT NULL DEFAULT 'per_domain',        -- per_domain | whole_slot
    max_accounts_per_proxy_override INTEGER,
    token_hash TEXT NOT NULL,
    token_enc TEXT NOT NULL,                -- AES-256-GCM so Control Plane can return proxy URL on /slots/ensure
    primary_proxy_id TEXT REFERENCES proxies(id) ON DELETE SET NULL,
    pinned INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (project_id, external_identity_id)
);

CREATE INDEX IF NOT EXISTS idx_slots_primary_proxy ON slots(primary_proxy_id);
CREATE INDEX IF NOT EXISTS idx_slots_project ON slots(project_id);

CREATE TABLE IF NOT EXISTS slot_domain_overrides (
    slot_id TEXT NOT NULL REFERENCES slots(id) ON DELETE CASCADE,
    domain_key TEXT NOT NULL,
    proxy_id TEXT NOT NULL REFERENCES proxies(id) ON DELETE CASCADE,
    reason TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    expires_at TEXT,
    PRIMARY KEY (slot_id, domain_key)
);

CREATE INDEX IF NOT EXISTS idx_sdo_proxy ON slot_domain_overrides(proxy_id);

CREATE TABLE IF NOT EXISTS alerts (
    id TEXT PRIMARY KEY NOT NULL,
    kind TEXT NOT NULL,                     -- expiring_soon | expired | payment_required | domain_banned | domain_collision | low_reserve
    severity TEXT NOT NULL DEFAULT 'warning', -- info | warning | critical
    proxy_id TEXT REFERENCES proxies(id) ON DELETE CASCADE,
    slot_id TEXT REFERENCES slots(id) ON DELETE CASCADE,
    domain_key TEXT,
    message TEXT NOT NULL,
    acknowledged INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_alerts_ack_created ON alerts(acknowledged, created_at);

CREATE TABLE IF NOT EXISTS events (
    id TEXT PRIMARY KEY NOT NULL,
    event_type TEXT NOT NULL,
    proxy_id TEXT,
    slot_id TEXT,
    domain_key TEXT,
    detail TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_events_created ON events(created_at);
