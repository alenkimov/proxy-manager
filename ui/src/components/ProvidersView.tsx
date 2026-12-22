import { useState } from 'react';
import { Download, ExternalLink, KeyRound, RefreshCw, Trash2 } from 'lucide-react';
import { api } from '../api';
import { localizeApiError } from '../i18n/backend';
import { useI18n } from '../i18n/context';
import {
  formatDate,
  formatGb,
  formatShardXCycle,
  formatShardXResType,
  formatTime,
} from '../i18n/format';
import type { ProviderView, ProxyProtocol, SummaryResponse } from '../types';
import { SHARDX_REF_URL, ShardXIcon } from './ShardXIcon';

interface Props {
  summary: SummaryResponse | null;
  providers: ProviderView[];
  onRefresh: () => void;
  onToast: (msg: string) => void;
}

export function ProvidersView({ summary, providers, onRefresh, onToast }: Props) {
  const { locale, t } = useI18n();
  const [updating, setUpdating] = useState(false);

  const shardx = providers.find((p) => p.kind === 'shardx') ?? null;
  const [apiKeyInput, setApiKeyInput] = useState('');
  const [prefProto, setPrefProto] = useState<ProxyProtocol>(shardx?.preferred_protocol ?? 'http');
  const [syncEnabled, setSyncEnabled] = useState<boolean>(shardx?.sync_enabled ?? true);
  const [editingKey, setEditingKey] = useState(false);
  const [shardxBusy, setShardxBusy] = useState(false);
  const [orderBusyId, setOrderBusyId] = useState<number | null>(null);

  const feeds = summary?.feeds;

  const handleRefreshFeeds = async () => {
    setUpdating(true);
    try {
      const f = await api.refreshFeeds();
      onToast(
        t('providers.toastFeedsUpdated', {
          ipsum: f.ipsum_entries,
          vpn: f.vpn_cidrs,
          dc: f.datacenter_cidrs,
        })
      );
      onRefresh();
    } catch (e) {
      onToast(t('common.error', { message: localizeApiError(e, t) }));
    } finally {
      setUpdating(false);
    }
  };

  const handleSaveShardX = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!shardx && !apiKeyInput.trim()) {
      onToast(t('providers.toastKeyRequired'));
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
          ? t('providers.toastSynced', { imported: rep.imported, updated: rep.updated })
          : t('providers.toastConnected')
      );
      onRefresh();
    } catch (err) {
      onToast(t('providers.toastShardXError', { message: localizeApiError(err, t) }));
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
        r.expired > 0
          ? t('providers.toastSyncReportExpired', {
              imported: r.imported,
              updated: r.updated,
              expired: r.expired,
            })
          : t('providers.toastSyncReport', { imported: r.imported, updated: r.updated })
      );
      onRefresh();
    } catch (err) {
      onToast(t('providers.toastSyncError', { message: localizeApiError(err, t) }));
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
      onToast(t('providers.toastDisconnected'));
      onRefresh();
    } catch (err) {
      onToast(t('common.error', { message: localizeApiError(err, t) }));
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
      onToast(
        nextVal
          ? t('providers.toastAutoRenewalOn', { id: orderId })
          : t('providers.toastAutoRenewalOff', { id: orderId })
      );
      onRefresh();
    } catch (err) {
      onToast(t('providers.toastShardXError', { message: localizeApiError(err, t) }));
    } finally {
      setOrderBusyId(null);
    }
  };

  const handleRenewOrder = async (orderId: number) => {
    if (!shardx) return;
    setOrderBusyId(orderId);
    try {
      await api.renewShardXOrder(shardx.id, orderId);
      onToast(t('providers.toastOrderRenewed', { id: orderId }));
      onRefresh();
    } catch (err) {
      onToast(t('providers.toastRenewError', { message: localizeApiError(err, t) }));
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
          <span className="page-title">{t('providers.title')}</span>
        </div>
      </header>

      <div className="scroll-pane">
        <section className="surface-card">
          <div className="surface-card-head">
            <div className="row-flex" style={{ gap: 8 }}>
              <a
                href={SHARDX_REF_URL}
                target="_blank"
                rel="noopener noreferrer"
                className="row-flex"
                title={t('providers.shardxSiteTitle')}
                style={{ gap: 8, color: 'inherit', textDecoration: 'none' }}
              >
                <ShardXIcon size={15} />
                <strong style={{ fontSize: 12.5 }}>{t('providers.shardxTitle')}</strong>
              </a>
              {shardx ? (
                <span className="pill pill-green">{t('providers.statusConnected')}</span>
              ) : (
                <span className="pill">{t('providers.statusNotConfigured')}</span>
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
                    {t('providers.syncTime', { time: formatTime(shardx.last_synced_at, locale) })}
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
                  <KeyRound size={11} />{' '}
                  {editingKey ? t('providers.btnHide') : t('providers.btnConfigure')}
                </button>
                <button
                  type="button"
                  className="btn btn-xs"
                  disabled={shardxBusy}
                  onClick={handleSyncShardX}
                >
                  <RefreshCw size={11} className={shardxBusy ? 'pm-spin' : undefined} />{' '}
                  {t('providers.btnSync')}
                </button>
                <button
                  type="button"
                  className="btn btn-xs btn-danger"
                  disabled={shardxBusy}
                  onClick={handleDeleteShardX}
                  title={t('providers.disconnectTitle')}
                >
                  <Trash2 size={11} />
                </button>
              </div>
            )}
          </div>

          <div className="surface-card-body" style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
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
                    <span style={{ fontSize: 12, fontWeight: 500 }}>{t('providers.guideTitle')}</span>
                    <div className="row-flex" style={{ gap: 6 }}>
                      {!shardx && (
                        <a
                          href={SHARDX_REF_URL}
                          target="_blank"
                          rel="noopener noreferrer"
                          className="btn btn-xs"
                          style={{ textDecoration: 'none' }}
                        >
                          <ShardXIcon size={11} /> {t('providers.createAccountBtn')}{' '}
                          <ExternalLink size={11} />
                        </a>
                      )}
                      <a
                        href="https://dashboard.shardx.com/en/profile?tab=api-key"
                        target="_blank"
                        rel="noopener noreferrer"
                        className="btn btn-xs"
                        style={{ textDecoration: 'none' }}
                      >
                        {t('providers.openDashboardBtn')} <ExternalLink size={11} />
                      </a>
                      <a
                        href="https://docs.shardx.com/api-and-integrations/getting-started"
                        target="_blank"
                        rel="noopener noreferrer"
                        className="muted"
                        style={{ fontSize: 11.5, textDecoration: 'underline', textUnderlineOffset: 2 }}
                      >
                        {t('providers.docsLink')}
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
                      {t('providers.step1Before')}
                      <code>⋯</code>
                      {t('providers.step1Mid1')}
                      <code>Settings</code>
                      {t('providers.step1Mid2')}
                      <code>API</code>
                      {t('providers.step1After')}
                    </li>
                    <li>
                      {t('providers.step2Before')}
                      <code>Copy</code>
                      {t('providers.step2Mid')}
                      <code>AES-256-GCM</code>
                      {t('providers.step2After')}
                    </li>
                    <li>
                      {t('providers.step3Before')}
                      <code>del-np</code>
                      {t('providers.step3After')}
                    </li>
                  </ol>
                </div>
                <div className="form-grid" style={{ gridTemplateColumns: '1fr 140px auto', alignItems: 'end' }}>
                  <div className="field">
                    <label>
                      {t('providers.apiKeyLabel')} {shardx ? t('providers.apiKeyKeepHint') : ''}
                    </label>
                    <input
                      className="input mono"
                      type="password"
                      autoComplete="off"
                      placeholder={
                        shardx ? t('providers.apiKeySetPlaceholder') : t('providers.apiKeyPlaceholder')
                      }
                      value={apiKeyInput}
                      onChange={(e) => setApiKeyInput(e.target.value)}
                    />
                  </div>
                  <div className="field">
                    <label>{t('providers.syncProtocolLabel')}</label>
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
                      ? t('providers.btnChecking')
                      : shardx
                      ? t('providers.btnSaveAndSync')
                      : t('providers.btnConnectAndSync')}
                  </button>
                </div>
                <label style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 12 }}>
                  <input
                    type="checkbox"
                    checked={syncEnabled}
                    onChange={(e) => setSyncEnabled(e.target.checked)}
                  />
                  <span>{t('providers.hourlySyncLabel')}</span>
                </label>
              </form>
            )}

            {shardx && sxState && (
              <>
                <div className="kv-grid" style={{ gridTemplateColumns: 'repeat(4, minmax(140px, 1fr))' }}>
                  <div className="kv-item">
                    <span className="kv-label">{t('providers.walletBalance')}</span>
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
                    <span className="kv-label">{t('providers.upcomingRenewals')}</span>
                    <span
                      className="kv-val mono"
                      style={{
                        fontSize: 16,
                        fontWeight: 600,
                        color: lowBalance ? 'var(--amber)' : undefined,
                      }}
                      title={
                        lowBalance
                          ? t('providers.lowBalanceTitle')
                          : t('providers.upcomingRenewalsTitle')
                      }
                    >
                      {fmtUsdCents(sxState.upcoming_auto_renewal_cents)}
                    </span>
                  </div>
                  <div className="kv-item">
                    <span className="kv-label">{t('providers.activeOrders')}</span>
                    <span className="kv-val mono" style={{ fontSize: 16, fontWeight: 600 }}>
                      {sxState.active_orders_count}
                    </span>
                  </div>
                  <div className="kv-item">
                    <span className="kv-label">{t('providers.proxiesInTable')}</span>
                    <span className="kv-val mono" style={{ fontSize: 16, fontWeight: 600 }}>
                      {shardx.proxies_count}
                    </span>
                  </div>
                </div>

                {sxState.residential.length > 0 && (
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                    <div className="insp-title">{t('providers.residentialTraffic')}</div>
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
                                {formatShardXResType(r.proxy_type, t)}
                              </span>
                              <span className="mono" style={{ fontSize: 11.5 }}>
                                {formatGb(r.remain_bytes, t)} / {formatGb(r.total_bytes, t)}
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

                {sxState.orders.length > 0 && (
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                    <div className="insp-title">
                      {t('providers.ordersTitle', { count: sxState.orders.length })}
                    </div>
                    <div
                      style={{
                        border: '1px solid var(--border)',
                        borderRadius: 7,
                        overflowX: 'auto',
                      }}
                    >
                      <table className="data-grid">
                        <thead>
                          <tr>
                            <th>{t('providers.colOrder')}</th>
                            <th>{t('providers.colProduct')}</th>
                            <th>{t('providers.colQty')}</th>
                            <th>{t('providers.colExpires')}</th>
                            <th>{t('providers.colRenewal')}</th>
                            <th style={{ textAlign: 'right' }}>{t('providers.colAutoRenewal')}</th>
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
                                  {ord.tag && ord.tag.trim().toLowerCase() !== 'none' && (
                                    <span className="pill" style={{ marginLeft: 6, fontSize: 10 }}>
                                      {ord.tag}
                                    </span>
                                  )}
                                </td>
                                <td>
                                  <span>{ord.product_name}</span>
                                  <span className="muted" style={{ marginLeft: 6, fontSize: 11 }}>
                                    {formatShardXCycle(ord.cycle_name, t)}
                                  </span>
                                  {isOnHold && (
                                    <span className="pill pill-amber" style={{ marginLeft: 6 }}>
                                      {t('providers.statusOnHold')}
                                    </span>
                                  )}
                                </td>
                                <td className="mono">
                                  {ord.renewal_quantity > 0 && ord.renewal_quantity !== ord.quantity
                                    ? `${ord.quantity} → ${ord.renewal_quantity}`
                                    : ord.quantity || '—'}
                                </td>
                                <td className="mono sec">
                                  {ord.expires_at ? formatDate(ord.expires_at, locale) : '—'}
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
                                        {t('providers.btnRenew')}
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
                                        {ord.auto_renewal
                                          ? t('providers.autoOn')
                                          : t('providers.autoOff')}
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
            <strong style={{ fontSize: 12.5 }}>{t('providers.feedsTitle')}</strong>
            <button
              type="button"
              className="btn btn-xs"
              disabled={updating}
              onClick={handleRefreshFeeds}
            >
              <Download size={11} />{' '}
              {updating ? t('providers.btnDownloading') : t('providers.btnRefreshFeeds')}
            </button>
          </div>
          <div className="surface-card-body">
            <p className="muted" style={{ margin: '0 0 10px', fontSize: 12 }}>
              {t('providers.feedsDescBefore')}
              <code>ipsum</code>
              {t('providers.feedsDescMid1')}
              <code>X4BNet</code>
              {t('providers.feedsDescMid2')}
              <code>DC / ISP</code>
              {t('providers.feedsDescAfter')}
            </p>
            <div className="kv-grid" style={{ gridTemplateColumns: 'repeat(4, minmax(140px, 1fr))' }}>
              <div className="kv-item">
                <span className="kv-label">{t('providers.lblIpsum')}</span>
                <span className="kv-val mono" style={{ fontSize: 16, fontWeight: 600 }}>
                  {feeds?.ipsum_entries ?? 0}
                </span>
              </div>
              <div className="kv-item">
                <span className="kv-label">{t('providers.lblVpn')}</span>
                <span className="kv-val mono" style={{ fontSize: 16, fontWeight: 600 }}>
                  {feeds?.vpn_cidrs ?? 0}
                </span>
              </div>
              <div className="kv-item">
                <span className="kv-label">{t('providers.lblDc')}</span>
                <span className="kv-val mono" style={{ fontSize: 16, fontWeight: 600 }}>
                  {feeds?.datacenter_cidrs ?? 0}
                </span>
              </div>
              <div className="kv-item">
                <span className="kv-label">{t('providers.lblMmdb')}</span>
                <span className="kv-val" style={{ fontSize: 14, fontWeight: 500 }}>
                  {feeds?.mmdb_city_loaded ? 'City ✓' : 'City —'} ·{' '}
                  {feeds?.mmdb_asn_loaded ? 'ASN ✓' : 'ASN —'}
                </span>
              </div>
            </div>
            <p className="muted" style={{ margin: '10px 0 0', fontSize: 12 }}>
              {t('providers.mmdbDescBefore')}
              <code>GeoLite2-City.mmdb</code>
              {t('providers.mmdbDescMid1')}
              <code>GeoLite2-ASN.mmdb</code>
              {t('providers.mmdbDescMid2')}
              <code>data/feeds/</code>
              {t('providers.mmdbDescAfter')}
            </p>
          </div>
        </section>
      </div>
    </>
  );
}

function fmtUsdCents(cents: number): string {
  return `$${(cents / 100).toFixed(2)}`;
}
