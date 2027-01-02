-- Wave 5: True 1h sliding health window buckets and exponentially-decayed endpoint-class latency metrics

CREATE TABLE IF NOT EXISTS proxy_health_buckets (
    proxy_id TEXT NOT NULL REFERENCES proxies(id) ON DELETE CASCADE,
    domain_key TEXT NOT NULL,
    bucket_minute INTEGER NOT NULL,
    l4_errors INTEGER NOT NULL DEFAULT 0,
    l4_ok INTEGER NOT NULL DEFAULT 0,
    rto_errors INTEGER NOT NULL DEFAULT 0,
    l7_403 INTEGER NOT NULL DEFAULT 0,
    l7_429 INTEGER NOT NULL DEFAULT 0,
    l7_200 INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (proxy_id, domain_key, bucket_minute)
);

CREATE INDEX IF NOT EXISTS idx_phb_minute ON proxy_health_buckets(bucket_minute);

CREATE TABLE IF NOT EXISTS proxy_endpoint_metrics (
    proxy_id TEXT NOT NULL REFERENCES proxies(id) ON DELETE CASCADE,
    domain_key TEXT NOT NULL,
    endpoint_class TEXT NOT NULL DEFAULT 'default',
    weight_total REAL NOT NULL DEFAULT 0.0,
    weight_200 REAL NOT NULL DEFAULT 0.0,
    weight_403 REAL NOT NULL DEFAULT 0.0,
    weight_429 REAL NOT NULL DEFAULT 0.0,
    weight_rto REAL NOT NULL DEFAULT 0.0,
    weight_l4_err REAL NOT NULL DEFAULT 0.0,
    ewma_latency_ms REAL,
    hist_bins_json TEXT NOT NULL DEFAULT '[]',
    updated_at TEXT NOT NULL,
    PRIMARY KEY (proxy_id, domain_key, endpoint_class)
);

CREATE INDEX IF NOT EXISTS idx_pem_domain_class ON proxy_endpoint_metrics(domain_key, endpoint_class);
