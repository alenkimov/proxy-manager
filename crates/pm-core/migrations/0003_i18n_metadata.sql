-- Structured i18n metadata for alerts and persisted application settings (e.g. UI/tray locale)

ALTER TABLE alerts ADD COLUMN message_code TEXT;
ALTER TABLE alerts ADD COLUMN message_params_json TEXT;

CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
