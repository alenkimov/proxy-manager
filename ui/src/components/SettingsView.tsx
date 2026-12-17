import { useState } from 'react';
import { Copy, Download } from 'lucide-react';
import { api } from '../api';
import type { SummaryResponse } from '../types';

interface Props {
  summary: SummaryResponse | null;
  onRefresh: () => void;
  onToast: (msg: string) => void;
}

export function SettingsView({ summary, onRefresh, onToast }: Props) {
  const [updating, setUpdating] = useState(false);
  const bind = summary?.proxy_bind ?? '127.0.0.1:1080';
  const feeds = summary?.feeds;

  const snippet = `# 1. curl_cffi (HTTP CONNECT, 1 локальный RTT, TLS-отпечаток не тронут)
proxy = "http://<slot_id>:<slot_token>@${bind}"

# 2. kurigram / Pyrogram (Telegram MTProto — SOCKS5, 0 утечек реального пароля)
proxy = {
    "scheme": "socks5",
    "hostname": "${bind.split(':')[0]}",
    "port": ${bind.split(':')[1] ?? '1080'},
    "username": "<slot_id>",
    "password": "<slot_token>",
}

# 3. httpx (Python) / reqwest (Rust)
proxy = "http://<slot_id>:<slot_token>@${bind}"

# 4. Быстрый тест через curl
curl -x "http://<slot_id>:<slot_token>@${bind}" https://ipwho.is/`;

  const handleRefreshFeeds = async () => {
    setUpdating(true);
    try {
      const f = await api.refreshFeeds();
      onToast(`Офлайн-базы обновлены: ipsum=${f.ipsum_entries}, VPN=${f.vpn_cidrs}, DC=${f.datacenter_cidrs}`);
      onRefresh();
    } catch (e) {
      onToast(`Ошибка: ${(e as Error).message}`);
    } finally {
      setUpdating(false);
    }
  };

  return (
    <>
      <header className="command-bar">
        <div className="command-left">
          <span className="page-title">Офлайн-базы и интеграция</span>
        </div>
        <div className="command-right">
          <button
            type="button"
            className="btn btn-primary"
            disabled={updating}
            onClick={handleRefreshFeeds}
          >
            <Download size={13} /> {updating ? 'Загрузка...' : 'Обновить ipsum + X4BNet'}
          </button>
        </div>
      </header>

      <div className="scroll-pane">
        <section className="surface-card">
          <div className="surface-card-head">
            <strong style={{ fontSize: 12.5 }}>Офлайн IP-интеллект (RAM / mmap, &lt; 1 µs)</strong>
          </div>
          <div className="surface-card-body">
            <div className="kv-grid" style={{ gridTemplateColumns: 'repeat(4, minmax(140px, 1fr))' }}>
              <div className="kv-item">
                <span className="kv-label">stamparm/ipsum (IP)</span>
                <span className="kv-val mono" style={{ fontSize: 16, fontWeight: 600 }}>
                  {feeds?.ipsum_entries ?? 0}
                </span>
              </div>
              <div className="kv-item">
                <span className="kv-label">X4BNet VPN CIDRs</span>
                <span className="kv-val mono" style={{ fontSize: 16, fontWeight: 600 }}>
                  {feeds?.vpn_cidrs ?? 0}
                </span>
              </div>
              <div className="kv-item">
                <span className="kv-label">X4BNet Datacenter CIDRs</span>
                <span className="kv-val mono" style={{ fontSize: 16, fontWeight: 600 }}>
                  {feeds?.datacenter_cidrs ?? 0}
                </span>
              </div>
              <div className="kv-item">
                <span className="kv-label">MaxMind MMDB (City / ASN)</span>
                <span className="kv-val" style={{ fontSize: 14, fontWeight: 500 }}>
                  {feeds?.mmdb_city_loaded ? 'City ✓' : 'City —'} ·{' '}
                  {feeds?.mmdb_asn_loaded ? 'ASN ✓' : 'ASN —'}
                </span>
              </div>
            </div>
            <p className="muted" style={{ margin: '10px 0 0', fontSize: 12 }}>
              Опциональные файлы <code>GeoLite2-City.mmdb</code> и <code>GeoLite2-ASN.mmdb</code>{' '}
              можно положить в <code>data/feeds/</code> — движок подгрузит их через{' '}
              <code>mmap</code> автоматически.
            </p>
          </div>
        </section>

        <section className="surface-card">
          <div className="surface-card-head">
            <strong style={{ fontSize: 12.5 }}>Подключение клиентов (чистый L4 TCP passthrough)</strong>
            <button
              type="button"
              className="btn btn-xs"
              onClick={() => {
                navigator.clipboard.writeText(snippet);
                onToast('Сниппет скопирован');
              }}
            >
              <Copy size={11} /> Копировать
            </button>
          </div>
          <div className="surface-card-body">
            <pre className="code-block">{snippet}</pre>
          </div>
        </section>
      </div>
    </>
  );
}
