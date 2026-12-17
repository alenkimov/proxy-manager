import { useState } from 'react';
import { Cloud, Copy, Download, ExternalLink, KeyRound, RefreshCw, Trash2 } from 'lucide-react';
import { api } from '../api';
import type { ProviderView, ProxyProtocol, SummaryResponse } from '../types';

interface Props {
  summary: SummaryResponse | null;
  providers: ProviderView[];
  onRefresh: () => void;
  onToast: (msg: string) => void;
}

export function SettingsView({ summary, providers, onRefresh, onToast }: Props) {
  const [updating, setUpdating] = useState(false);

  // ShardX form & busy state
  const shardx = providers.find((p) => p.kind === 'shardx') ?? null;
  const [apiKeyInput, setApiKeyInput] = useState('');
  const [prefProto, setPrefProto] = useState<ProxyProtocol>(shardx?.preferred_protocol ?? 'http');
  const [syncEnabled, setSyncEnabled] = useState<boolean>(shardx?.sync_enabled ?? true);
  const [editingKey, setEditingKey] = useState(false);
  const [shardxBusy, setShardxBusy] = useState(false);
  const [orderBusyId, setOrderBusyId] = useState<number | null>(null);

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
      onToast(
        `Офлайн-базы обновлены: ipsum=${f.ipsum_entries}, VPN=${f.vpn_cidrs}, DC=${f.datacenter_cidrs}`
      );
      onRefresh();
    } catch (e) {
      onToast(`Ошибка: ${(e as Error).message}`);
    } finally {
      setUpdating(false);
    }
  };

  const handleSaveShardX = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!shardx && !apiKeyInput.trim()) {
      onToast('Вставьте API-ключ ShardX');
      return;
    }
    setShardxBusy(true);
    try {
      const res = await api.upsertShardXProvider({
        name: shardx?.name ?? 'ShardX',
        api_key: apiKeyInput.trim() || undefined,
        preferred_protocol: prefProto,
        sync_enabled: syncEnabled,
        sync_now: true,
      });
      setApiKeyInput('');
      setEditingKey(false);
      const rep = res.sync_report;
      onToast(
        rep
          ? `ShardX синхронизирован: +${rep.imported} новых, ${rep.updated} обновлено`
          : 'ShardX подключён'
      );
      onRefresh();
    } catch (err) {
      onToast(`Ошибка ShardX: ${(err as Error).message}`);
    } finally {
      setShardxBusy(false);
    }
  };

  const handleSyncShardX = async () => {
    if (!shardx || shardxBusy) return;
    setShardxBusy(true);
    try {
      const res = await api.syncProvider(shardx.id);
      const r = res.report;
      onToast(
        `ShardX: +${r.imported} новых, ${r.updated} обновлено${r.expired > 0 ? `, истекло: ${r.expired}` : ''}`
      );
      onRefresh();
    } catch (err) {
      onToast(`Ошибка синхронизации ShardX: ${(err as Error).message}`);
    } finally {
      setShardxBusy(false);
    }
  };

  const handleDeleteShardX = async () => {
    if (!shardx || shardxBusy) return;
    setShardxBusy(true);
    try {
      await api.deleteProvider(shardx.id);
      setEditingKey(false);
      onToast('ShardX отключён (существующие прокси сохранены в базе)');
      onRefresh();
    } catch (err) {
      onToast(`Ошибка: ${(err as Error).message}`);
    } finally {
      setShardxBusy(false);
    }
  };

  const handleToggleAutoRenewal = async (orderId: number, current: boolean | null) => {
    if (!shardx) return;
    setOrderBusyId(orderId);
    const nextVal = !Boolean(current);
    try {
      await api.setShardXOrderAutoRenewal(shardx.id, orderId, nextVal);
      onToast(`Заказ #${orderId}: автопродление ${nextVal ? 'включено' : 'выключено'}`);
      onRefresh();
    } catch (err) {
      onToast(`Ошибка ShardX: ${(err as Error).message}`);
    } finally {
      setOrderBusyId(null);
    }
  };

  const handleRenewOrder = async (orderId: number) => {
    if (!shardx) return;
    setOrderBusyId(orderId);
    try {
      await api.renewShardXOrder(shardx.id, orderId);
      onToast(`Заказ #${orderId} успешно продлён`);
      onRefresh();
    } catch (err) {
      onToast(`Ошибка продления: ${(err as Error).message}`);
    } finally {
      setOrderBusyId(null);
    }
  };

  const sxState = shardx?.balance_cache ?? null;
  const lowBalance =
    sxState != null &&
    sxState.upcoming_auto_renewal_cents > 0 &&
    sxState.wallet_balance_cents < sxState.upcoming_auto_renewal_cents;

  return (
    <>
      <header className="command-bar">
        <div className="command-left">
          <span className="page-title">Провайдеры, базы и клиенты</span>
        </div>
        <div className="command-right">
          {shardx && (
            <button
              type="button"
              className="btn"
              disabled={shardxBusy}
              onClick={handleSyncShardX}
            >
              <RefreshCw size={13} className={shardxBusy ? 'pm-spin' : undefined} /> Синхр. ShardX
            </button>
          )}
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
        {/* ShardX Cloud API Provider Integration */}
        <section className="surface-card">
          <div className="surface-card-head">
            <div className="row-flex" style={{ gap: 8 }}>
              <Cloud size={14} className="sec" />
              <strong style={{ fontSize: 12.5 }}>ShardX Cloud API</strong>
              {shardx ? (
                <span className="pill pill-green">подключён</span>
              ) : (
                <span className="pill">не настроен</span>
              )}
              {sxState?.email && (
                <span className="mono muted" style={{ fontSize: 11.5 }}>
                  {sxState.email}
                </span>
              )}
            </div>
            {shardx && (
              <div className="row-flex" style={{ gap: 6 }}>
                {shardx.last_synced_at && (
                  <span className="mono muted" style={{ fontSize: 11 }}>
                    синк: {new Date(shardx.last_synced_at).toLocaleTimeString()}
                  </span>
                )}
                <button
                  type="button"
                  className="btn btn-xs"
                  onClick={() => {
                    setPrefProto(shardx.preferred_protocol);
                    setSyncEnabled(shardx.sync_enabled);
                    setEditingKey((v) => !v);
                  }}
                >
                  <KeyRound size={11} /> {editingKey ? 'Скрыть' : 'Настройки'}
                </button>
                <button
                  type="button"
                  className="btn btn-xs"
                  disabled={shardxBusy}
                  onClick={handleSyncShardX}
                >
                  <RefreshCw size={11} className={shardxBusy ? 'pm-spin' : undefined} /> Синхронизировать
                </button>
                <button
                  type="button"
                  className="btn btn-xs btn-danger"
                  disabled={shardxBusy}
                  onClick={handleDeleteShardX}
                  title="Отключить ShardX API (прокси останутся в таблице)"
                >
                  <Trash2 size={11} />
                </button>
              </div>
            )}
          </div>

          <div className="surface-card-body" style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
            {/* Setup / Edit Credentials Form */}
            {(!shardx || editingKey) && (
              <form
                onSubmit={handleSaveShardX}
                style={{ display: 'flex', flexDirection: 'column', gap: 12 }}
              >
                <div
                  style={{
                    padding: '10px 12px',
                    borderRadius: 7,
                    background: 'var(--bg-surface)',
                    border: '1px solid var(--border)',
                    display: 'flex',
                    flexDirection: 'column',
                    gap: 8,
                  }}
                >
                  <div className="row-flex" style={{ justifyContent: 'space-between', gap: 8 }}>
                    <span style={{ fontSize: 12, fontWeight: 500 }}>Где взять API-ключ ShardX</span>
                    <div className="row-flex" style={{ gap: 6 }}>
                      <a
                        href="https://dashboard.shardx.com/en/profile?tab=api-key"
                        target="_blank"
                        rel="noopener noreferrer"
                        className="btn btn-xs"
                        style={{ textDecoration: 'none' }}
                      >
                        Открыть кабинет (API) <ExternalLink size={11} />
                      </a>
                      <a
                        href="https://docs.shardx.com/api-and-integrations/getting-started"
                        target="_blank"
                        rel="noopener noreferrer"
                        className="muted"
                        style={{ fontSize: 11.5, textDecoration: 'underline', textUnderlineOffset: 2 }}
                      >
                        Документация
                      </a>
                    </div>
                  </div>
                  <ol
                    className="sec"
                    style={{
                      margin: 0,
                      paddingLeft: 18,
                      fontSize: 12,
                      lineHeight: 1.55,
                    }}
                  >
                    <li>
                      Перейдите по кнопке выше (или в кабинете ShardX нажмите <code>⋯</code> рядом с
                      профилем внизу слева → <code>Settings</code> → вкладка <code>API</code>).
                    </li>
                    <li>
                      Нажмите <code>Copy</code> и вставьте ключ ниже — он сохранится локально в
                      зашифрованном виде (<code>AES-256-GCM</code>).
                    </li>
                    <li>
                      После подключения автоматически подтянутся баланс, активные заказы, реальные
                      сроки, автопродление, <code>del-np</code> и TCP/p0f отпечатки.
                    </li>
                  </ol>
                </div>
                <div className="form-grid" style={{ gridTemplateColumns: '1fr 140px auto', alignItems: 'end' }}>
                  <div className="field">
                    <label>
                      API-ключ ShardX {shardx ? '(оставьте пустым, чтобы не менять)' : ''}
                    </label>
                    <input
                      className="input mono"
                      type="password"
                      autoComplete="off"
                      placeholder={shardx ? '•••••••••••••••• (задан)' : 'Bearer token из кабинета ShardX'}
                      value={apiKeyInput}
                      onChange={(e) => setApiKeyInput(e.target.value)}
                    />
                  </div>
                  <div className="field">
                    <label>Протокол синка</label>
                    <select
                      className="select"
                      value={prefProto}
                      onChange={(e) => setPrefProto(e.target.value as ProxyProtocol)}
                    >
                      <option value="http">HTTP</option>
                      <option value="socks5">SOCKS5</option>
                    </select>
                  </div>
                  <button type="submit" className="btn btn-primary" disabled={shardxBusy}>
                    {shardxBusy
                      ? 'Проверка...'
                      : shardx
                      ? 'Сохранить и синк'
                      : 'Подключить и синхронизировать'}
                  </button>
                </div>
                <label style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 12 }}>
                  <input
                    type="checkbox"
                    checked={syncEnabled}
                    onChange={(e) => setSyncEnabled(e.target.checked)}
                  />
                  <span>Фоновая синхронизация каждый час</span>
                </label>
              </form>
            )}

            {/* Connected Dashboard: Balance + Residential Traffic + Orders */}
            {shardx && sxState && (
              <>
                <div className="kv-grid" style={{ gridTemplateColumns: 'repeat(4, minmax(140px, 1fr))' }}>
                  <div className="kv-item">
                    <span className="kv-label">Баланс кошелька</span>
                    <span
                      className="kv-val mono"
                      style={{
                        fontSize: 16,
                        fontWeight: 600,
                        color: lowBalance ? 'var(--amber)' : 'var(--green)',
                      }}
                    >
                      {fmtUsdCents(sxState.wallet_balance_cents)}
                    </span>
                  </div>
                  <div className="kv-item">
                    <span className="kv-label">Автопродлений на сумму</span>
                    <span
                      className="kv-val mono"
                      style={{
                        fontSize: 16,
                        fontWeight: 600,
                        color: lowBalance ? 'var(--amber)' : undefined,
                      }}
                      title={
                        lowBalance
                          ? 'Баланса кошелька не хватит на все автопродления!'
                          : 'Сумма ближайших автопродлений активных заказов'
                      }
                    >
                      {fmtUsdCents(sxState.upcoming_auto_renewal_cents)}
                    </span>
                  </div>
                  <div className="kv-item">
                    <span className="kv-label">Активных заказов</span>
                    <span className="kv-val mono" style={{ fontSize: 16, fontWeight: 600 }}>
                      {sxState.active_orders_count}
                    </span>
                  </div>
                  <div className="kv-item">
                    <span className="kv-label">Прокси в таблице</span>
                    <span className="kv-val mono" style={{ fontSize: 16, fontWeight: 600 }}>
                      {shardx.proxies_count}
                    </span>
                  </div>
                </div>

                {/* Residential Traffic Balances */}
                {sxState.residential.length > 0 && (
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                    <div className="insp-title">Резидентский трафик</div>
                    <div className="kv-grid" style={{ gridTemplateColumns: 'repeat(3, minmax(160px, 1fr))' }}>
                      {sxState.residential.map((r) => {
                        const pct =
                          r.total_bytes > 0
                            ? Math.min(100, Math.max(0, Math.round((r.remain_bytes / r.total_bytes) * 100)))
                            : 0;
                        return (
                          <div key={r.proxy_type} className="kv-item" style={{ gap: 5 }}>
                            <div className="row-flex" style={{ justifyContent: 'space-between' }}>
                              <span className="kv-label" style={{ textTransform: 'uppercase' }}>
                                {r.proxy_type}
                              </span>
                              <span className="mono" style={{ fontSize: 11.5 }}>
                                {fmtGb(r.remain_bytes)} / {fmtGb(r.total_bytes)}
                              </span>
                            </div>
                            <span className="slot-bar" style={{ width: '100%' }}>
                              <span
                                className="slot-bar-fill"
                                style={{
                                  width: `${pct}%`,
                                  background: pct < 15 ? 'var(--amber)' : 'var(--green)',
                                }}
                              />
                            </span>
                          </div>
                        );
                      })}
                    </div>
                  </div>
                )}

                {/* Active & On-Hold Orders Table */}
                {sxState.orders.length > 0 && (
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                    <div className="insp-title">Заказы ShardX ({sxState.orders.length})</div>
                    <div
                      style={{
                        border: '1px solid var(--border)',
                        borderRadius: 7,
                        overflow: 'hidden',
                      }}
                    >
                      <table className="data-grid">
                        <thead>
                          <tr>
                            <th>Заказ</th>
                            <th>Продукт</th>
                            <th>Кол-во</th>
                            <th>Истекает</th>
                            <th>Продление</th>
                            <th style={{ textAlign: 'right' }}>Автопродление</th>
                          </tr>
                        </thead>
                        <tbody>
                          {sxState.orders.map((ord) => {
                            const isDcIsp = !ord.product_name.toLowerCase().includes('residential');
                            const isOnHold = ord.status === 'on-hold';
                            return (
                              <tr key={ord.order_id}>
                                <td className="mono">
                                  #{ord.order_id}
                                  {ord.tag && (
                                    <span className="pill" style={{ marginLeft: 6, fontSize: 10 }}>
                                      {ord.tag}
                                    </span>
                                  )}
                                </td>
                                <td>
                                  <span>{ord.product_name}</span>
                                  <span className="muted" style={{ marginLeft: 6, fontSize: 11 }}>
                                    {ord.cycle_name}
                                  </span>
                                  {isOnHold && (
                                    <span className="pill pill-amber" style={{ marginLeft: 6 }}>
                                      on-hold
                                    </span>
                                  )}
                                </td>
                                <td className="mono">
                                  {ord.renewal_quantity > 0 && ord.renewal_quantity !== ord.quantity
                                    ? `${ord.quantity} → ${ord.renewal_quantity}`
                                    : ord.quantity || '—'}
                                </td>
                                <td className="mono sec">
                                  {ord.expires_at ? new Date(ord.expires_at).toLocaleDateString() : '—'}
                                </td>
                                <td className="mono">
                                  {ord.renewal_price > 0
                                    ? fmtUsdCents(ord.renewal_price)
                                    : ord.price_paid > 0
                                    ? fmtUsdCents(ord.price_paid)
                                    : '—'}
                                </td>
                                <td style={{ textAlign: 'right' }}>
                                  <div className="row-flex" style={{ justifyContent: 'flex-end', gap: 6 }}>
                                    {isOnHold && (
                                      <button
                                        type="button"
                                        className="btn btn-xs btn-primary"
                                        disabled={orderBusyId === ord.order_id}
                                        onClick={() => handleRenewOrder(ord.order_id)}
                                      >
                                        Продлить
                                      </button>
                                    )}
                                    {isDcIsp && (
                                      <button
                                        type="button"
                                        className={`btn btn-xs ${
                                          ord.auto_renewal ? '' : 'btn-danger'
                                        }`}
                                        disabled={orderBusyId === ord.order_id}
                                        onClick={() =>
                                          handleToggleAutoRenewal(ord.order_id, ord.auto_renewal)
                                        }
                                      >
                                        {ord.auto_renewal ? 'Авто: Вкл' : 'Авто: Выкл'}
                                      </button>
                                    )}
                                  </div>
                                </td>
                              </tr>
                            );
                          })}
                        </tbody>
                      </table>
                    </div>
                  </div>
                )}
              </>
            )}
          </div>
        </section>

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

function fmtUsdCents(cents: number): string {
  return `$${(cents / 100).toFixed(2)}`;
}

function fmtGb(bytes: number): string {
  if (bytes <= 0) return '0 GB';
  const gb = bytes / 1_073_741_824;
  if (gb < 1) return `${(bytes / 1_048_576).toFixed(0)} MB`;
  return `${gb.toFixed(2)} GB`;
}
