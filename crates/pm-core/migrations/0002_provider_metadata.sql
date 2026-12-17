-- Provider sync metadata on providers and proxies

ALTER TABLE providers ADD COLUMN last_synced_at TEXT;

ALTER TABLE proxies ADD COLUMN provider_order_id INTEGER;
ALTER TABLE proxies ADD COLUMN provider_meta_json TEXT NOT NULL DEFAULT '{}';

CREATE INDEX IF NOT EXISTS idx_proxies_provider_order ON proxies(provider_id, provider_order_id);
