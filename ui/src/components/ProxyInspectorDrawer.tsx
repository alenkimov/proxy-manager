import { useEffect, useState } from 'react';
import { ArrowLeftRight, Ban, Copy, Eye, RefreshCw, RotateCw, Trash2, X } from 'lucide-react';
import { api } from '../api';
import { localizeApiError } from '../i18n/backend';
import { useI18n } from '../i18n/context';
import { formatBytes, formatDate } from '../i18n/format';
import type { ProxyStatus, ProxyView, SlotView } from '../types';
import { formatSlotCardSubtitle, formatSlotOccupancyLabel } from '../utils/slotOccupancy';
import { CountryFlag } from './CountryFlag';
import { StatusDot } from './ProxiesTable';
import {
  formatDomainPillTooltip,
  formatUtcToLocalInput,
  ipTypeLabel,
  kindLabel,
  parseLocalInputToIso,
  parseTagList,
} from './proxyViewModel';
import { ShardXIcon } from './ShardXIcon';

interface DrawerProps {
  proxy: ProxyView;
  boundSlots: SlotView[];
  isChecking: boolean;
  onClose: () => void;
  onCheck: () => void;
  onSwapAll: () => void;
  onRotate: () => void;
  onReveal: () => void;
  onRefresh: () => void;
  onToast: (msg: string) => void;
}

function InspectorNetworkSection({ proxy }: { proxy: ProxyView }) {
  const { t } = useI18n();
  return (
    <div className="insp-section">
      <div className="insp-title">{t('inspector.secNetwork')}</div>
      <div className="kv-grid">
        <div className="kv-item">
          <span className="kv-label">{t('inspector.lblExitIp')}</span>
          <span className="kv-val mono">{proxy.intel?.exit_ip ?? '—'}</span>
        </div>
        <div className="kv-item">
          <span className="kv-label">{t('inspector.lblGeo')}</span>
          <span className="kv-val row-flex" style={{ gap: 5 }}>
            {proxy.intel?.country_code && <CountryFlag code={proxy.intel.country_code} />}
            <span>
              {proxy.intel?.country_code
                ? `${proxy.intel.country_code}${proxy.intel.city ? `, ${proxy.intel.city}` : ''}`
                : '—'}
            </span>
          </span>
        </div>
        <div className="kv-item">
          <span className="kv-label">{t('inspector.lblAsnType')}</span>
          <span className="kv-val" title={proxy.intel?.asn_org ?? ''}>
            {proxy.intel?.asn ? `AS${proxy.intel.asn}` : '—'}
            {proxy.intel?.ip_type ? ` · ${ipTypeLabel(proxy.intel.ip_type, t)}` : ''}
          </span>
        </div>
        <div className="kv-item">
          <span className="kv-label">{t('inspector.lblConnectPing')}</span>
          <span className="kv-val mono">
            {proxy.intel?.connect_ms ?? '—'} / {proxy.intel?.ping_ms ?? '—'} {t('unit.ms')}
          </span>
        </div>
        <div className="kv-item">
          <span className="kv-label">{t('inspector.lblFraudScore')}</span>
          <span className="kv-val mono">
            {proxy.intel?.fraud_score != null ? `${proxy.intel.fraud_score} / 100` : '—'}
          </span>
        </div>
        <div className="kv-item">
          <span className="kv-label">{t('inspector.lblTraffic')}</span>
          <span className="kv-val mono">
            {formatBytes(proxy.bytes_in, t)} / {formatBytes(proxy.bytes_out, t)}
          </span>
        </div>
      </div>
      {proxy.intel && proxy.intel.blocklist_hits.length > 0 && (
        <div className="row-flex">
          {proxy.intel.blocklist_hits.map((h) => (
            <span key={h} className="pill pill-red">
              {h}
            </span>
          ))}
        </div>
      )}
      {proxy.intel?.last_error && (
        <div style={{ fontSize: 11.5, color: 'var(--red)' }}>{proxy.intel.last_error}</div>
      )}
    </div>
  );
}

function InspectorShardXSection({
  proxy,
  onRefresh,
  onToast,
}: {
  proxy: ProxyView;
  onRefresh: () => void;
  onToast: (msg: string) => void;
}) {
  const { locale, t } = useI18n();
  const [p0fChoice, setP0fChoice] = useState(proxy.provider_meta?.p0f_signature ?? 'win11');
  const [shardxBusy, setShardxBusy] = useState(false);

  useEffect(() => {
    setP0fChoice(proxy.provider_meta?.p0f_signature ?? 'win11');
  }, [proxy]);

  const meta = proxy.provider_meta;
  if (meta?.provider_kind !== 'shardx' || meta.order_id == null) return null;

  const handleShardXDelNp = async () => {
    setShardxBusy(true);
    const nextVal = !Boolean(meta.del_np);
    try {
      await api.setShardXDelNp(proxy.id, nextVal);
      onToast(
        nextVal
          ? t('proxies.toastShardXDelNpOn', { host: proxy.host })
          : t('proxies.toastShardXDelNpOff', { host: proxy.host })
      );
      onRefresh();
    } catch (e) {
      onToast(t('proxies.toastShardXError', { message: localizeApiError(e, t) }));
    } finally {
      setShardxBusy(false);
    }
  };

  const handleShardXSignature = async () => {
    setShardxBusy(true);
    try {
      await api.setShardXSignature(proxy.id, p0fChoice);
      onToast(t('proxies.toastShardXSignature', { sig: p0fChoice, host: proxy.host }));
      onRefresh();
    } catch (e) {
      onToast(t('proxies.toastShardXError', { message: localizeApiError(e, t) }));
    } finally {
      setShardxBusy(false);
    }
  };

  return (
    <div className="insp-section">
      <div className="insp-title">
        <span className="row-flex" style={{ gap: 6 }}>
          <ShardXIcon size={13} /> {t('inspector.secShardX')}
        </span>
        <span className="mono muted">#{meta.order_id}</span>
      </div>
      <div className="kv-grid">
        <div className="kv-item">
          <span className="kv-label">{t('inspector.lblProduct')}</span>
          <span className="kv-val">{meta.product_name ?? 'DC / ISP'}</span>
        </div>
        <div className="kv-item">
          <span className="kv-label">{t('inspector.lblAutoRenewal')}</span>
          <span className="kv-val">
            {meta.del_np ? (
              <span className="pill pill-red">{t('inspector.delNpBadge')}</span>
            ) : meta.auto_renewal ? (
              <span className="pill pill-green">{t('common.on')}</span>
            ) : (
              <span className="muted">{t('common.off')}</span>
            )}
          </span>
        </div>
        <div className="kv-item">
          <span className="kv-label">{t('inspector.lblPaidUntil')}</span>
          <span className="kv-val mono">
            {proxy.expires_at ? formatDate(proxy.expires_at, locale) : '—'}
          </span>
        </div>
        <div className="kv-item">
          <span className="kv-label">{t('inspector.lblP0fOs')}</span>
          <span className="kv-val mono">{meta.p0f_signature ?? t('inspector.p0fDefault')}</span>
        </div>
      </div>

      <div className="row-flex" style={{ flexWrap: 'nowrap', gap: 6, marginTop: 4 }}>
        <select
          className="select mono"
          style={{ flex: 1, height: 28, fontSize: 12 }}
          aria-label={t('inspector.p0fAria')}
          value={p0fChoice}
          onChange={(e) => setP0fChoice(e.target.value)}
          disabled={shardxBusy}
        >
          <option value="win11">win11 (Windows 11)</option>
          <option value="win10">win10 (Windows 10)</option>
          <option value="macos">macos (macOS)</option>
          <option value="ios">ios (iOS)</option>
          <option value="android">android (Android)</option>
          <option value="linux">linux (Linux)</option>
        </select>
        <button
          type="button"
          className="btn btn-xs"
          disabled={shardxBusy}
          onClick={handleShardXSignature}
          title={t('inspector.p0fApplyTitle')}
        >
          {t('inspector.p0fApplyBtn')}
        </button>
      </div>

      <button
        type="button"
        className={`btn btn-xs ${meta.del_np ? '' : 'btn-danger'}`}
        style={{ width: '100%', justifyContent: 'center' }}
        disabled={shardxBusy}
        onClick={handleShardXDelNp}
      >
        {meta.del_np ? t('inspector.delNpCancelBtn') : t('inspector.delNpMarkBtn')}
      </button>
    </div>
  );
}

function InspectorSlotsSection({
  proxy,
  boundSlots,
  onToast,
}: {
  proxy: ProxyView;
  boundSlots: SlotView[];
  onToast: (msg: string) => void;
}) {
  const { t } = useI18n();
  return (
    <div className="insp-section">
      <div className="insp-title">
        <span>{t('inspector.secSlots')}</span>
        <span className="mono">{formatSlotOccupancyLabel(proxy)}</span>
      </div>
      {boundSlots.length === 0 ? (
        <div className="muted" style={{ fontSize: 12 }}>
          {t('inspector.slotsEmpty')}
        </div>
      ) : (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
          {boundSlots.map((s) => (
            <div
              key={s.id}
              style={{
                padding: '7px 10px',
                borderRadius: 7,
                background: 'var(--bg-surface)',
                border: '1px solid var(--border)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 8,
              }}
            >
              <div style={{ minWidth: 0 }}>
                <div style={{ fontSize: 12.5, fontWeight: 500 }}>{s.label}</div>
                <div className="mono muted" style={{ fontSize: 11 }}>
                  {formatSlotCardSubtitle(proxy.id, s)}
                </div>
              </div>
              <button
                type="button"
                className="btn btn-xs"
                onClick={() => {
                  navigator.clipboard.writeText(s.http_proxy_url).then(
                    () => onToast(t('proxies.toastCopiedSlotUrl')),
                    () => onToast(t('common.clipboardFailed'))
                  );
                }}
              >
                <Copy size={11} /> {t('inspector.btnUrl')}
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

function InspectorDomainsSection({
  proxy,
  onRefresh,
  onToast,
}: {
  proxy: ProxyView;
  onRefresh: () => void;
  onToast: (msg: string) => void;
}) {
  const { locale, t } = useI18n();
  const [banDomain, setBanDomain] = useState('');
  const [banTtl, setBanTtl] = useState('30');

  const handleBan = async () => {
    if (!banDomain.trim()) return;
    try {
      const ttl = parseInt(banTtl, 10);
      await api.banDomain(
        proxy.id,
        banDomain.trim(),
        Number.isFinite(ttl) && ttl > 0 ? ttl : undefined
      );
      onToast(t('proxies.toastDomainBanned', { domain: banDomain.trim(), label: proxy.label }));
      setBanDomain('');
      onRefresh();
    } catch (e) {
      onToast(t('common.error', { message: localizeApiError(e, t) }));
    }
  };

  return (
    <div className="insp-section">
      <div className="insp-title">{t('inspector.secDomainHealth')}</div>
      {proxy.domain_health.length > 0 && (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 5 }}>
          {proxy.domain_health.map((d) => (
            <div
              key={d.domain_key}
              style={{
                padding: '6px 9px',
                borderRadius: 6,
                background: 'var(--bg-surface)',
                border: '1px solid var(--border)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 8,
              }}
            >
              <div>
                <div className="mono" style={{ fontSize: 12 }}>
                  {d.domain_key}
                </div>
                <div className="mono muted" style={{ fontSize: 11 }}>
                  403:{d.l7_403_1h} · 429:{d.l7_429_1h} · 200:{d.l7_200_1h}
                </div>
              </div>
              {d.state === 'banned' ? (
                <button
                  type="button"
                  className="btn btn-xs"
                  onClick={async () => {
                    try {
                      await api.unbanDomain(proxy.id, d.domain_key);
                      onToast(t('proxies.toastDomainUnbanned', { domain: d.domain_key }));
                      onRefresh();
                    } catch (e) {
                      onToast(t('common.error', { message: localizeApiError(e, t) }));
                    }
                  }}
                >
                  {t('inspector.unbanBtn')}
                </button>
              ) : (
                <span
                  className={`pill ${d.state === 'healthy' ? 'pill-green' : 'pill-amber'}`}
                  title={formatDomainPillTooltip(d, locale, t)}
                >
                  {d.state === 'healthy'
                    ? t('domainState.healthy')
                    : d.state === 'half_open'
                    ? t('domainState.half_open')
                    : t('domainState.degraded')}
                </span>
              )}
            </div>
          ))}
        </div>
      )}
      <div className="row-flex" style={{ flexWrap: 'nowrap' }}>
        <input
          className="input"
          style={{ flex: 1, minWidth: 0 }}
          placeholder={t('inspector.banDomainPlaceholder')}
          value={banDomain}
          onChange={(e) => setBanDomain(e.target.value)}
        />
        <input
          className="input mono"
          style={{ width: 54 }}
          title={t('inspector.banTtlTitle')}
          value={banTtl}
          onChange={(e) => setBanTtl(e.target.value)}
        />
        <button type="button" className="btn btn-xs btn-danger" onClick={handleBan}>
          <Ban size={12} />
        </button>
      </div>
    </div>
  );
}

const STATUS_OPTIONS: ReadonlyArray<readonly [ProxyStatus, 'status.active' | 'status.degraded' | 'status.draining' | 'status.disabled' | 'status.payment_required' | 'status.expired']> = [
  ['active', 'status.active'],
  ['degraded', 'status.degraded'],
  ['draining', 'status.draining'],
  ['disabled', 'status.disabled'],
  ['payment_required', 'status.payment_required'],
  ['expired', 'status.expired'],
];

function InspectorEditForm({
  proxy,
  onClose,
  onRefresh,
  onToast,
}: {
  proxy: ProxyView;
  onClose: () => void;
  onRefresh: () => void;
  onToast: (msg: string) => void;
}) {
  const { t } = useI18n();
  const [label, setLabel] = useState(proxy.label);
  const [tags, setTags] = useState(proxy.tags.join(', '));
  const [maxSlots, setMaxSlots] = useState(proxy.max_slots);
  const [status, setStatus] = useState<ProxyStatus>(proxy.status);
  const initialExpires = formatUtcToLocalInput(proxy.expires_at);
  const [expires, setExpires] = useState(initialExpires);
  const [rotUrl, setRotUrl] = useState('');

  useEffect(() => {
    setLabel(proxy.label);
    setTags(proxy.tags.join(', '));
    setMaxSlots(proxy.max_slots);
    setStatus(proxy.status);
    setExpires(formatUtcToLocalInput(proxy.expires_at));
    setRotUrl('');
  }, [proxy]);

  const clearExpiryNow = async () => {
    try {
      await api.patchProxy(proxy.id, { expires_at: null });
      setExpires('');
      onToast(t('proxies.toastExpiryClearedOne'));
      onRefresh();
    } catch (e) {
      onToast(t('common.error', { message: localizeApiError(e, t) }));
    }
  };

  const saveEdit = async () => {
    try {
      const patch: Record<string, unknown> = {
        label,
        max_slots: maxSlots,
        status,
        tags: parseTagList(tags, false),
      };
      // Only send expires_at when modified so unrelated saves never truncate seconds or shift TZ.
      if (expires !== initialExpires) {
        patch.expires_at = parseLocalInputToIso(expires);
      }
      if (rotUrl.trim()) patch.rotation_url = rotUrl.trim();
      await api.patchProxy(proxy.id, patch);
      onToast(t('common.saved'));
      onRefresh();
    } catch (e) {
      onToast(t('common.error', { message: localizeApiError(e, t) }));
    }
  };

  return (
    <div className="insp-section">
      <div className="insp-title">{t('inspector.secParams')}</div>
      <div className="field">
        <label>{t('inspector.lblName')}</label>
        <input className="input" value={label} onChange={(e) => setLabel(e.target.value)} />
      </div>
      <div className="form-grid" style={{ gridTemplateColumns: '1fr 90px' }}>
        <div className="field">
          <label>{t('inspector.lblStatus')}</label>
          <select
            className="select"
            value={status}
            onChange={(e) => setStatus(e.target.value as ProxyStatus)}
          >
            {STATUS_OPTIONS.map(([val, key]) => (
              <option key={val} value={val}>
                {t(key)}
              </option>
            ))}
          </select>
        </div>
        <div className="field">
          <label>{t('inspector.lblMaxSlots')}</label>
          <input
            className="input mono"
            type="number"
            min={1}
            value={maxSlots}
            onChange={(e) => setMaxSlots(Number(e.target.value) || 1)}
          />
        </div>
      </div>
      <div className="field">
        <label>{t('inspector.lblTagsComma')}</label>
        <input className="input" value={tags} onChange={(e) => setTags(e.target.value)} />
      </div>
      <div className="field">
        <label>
          {proxy.provider_id ? t('inspector.lblExpiresApi') : t('inspector.lblExpiresOpt')}
        </label>
        <div className="row-flex" style={{ flexWrap: 'nowrap', gap: 6 }}>
          <input
            className="input"
            style={{ flex: 1, minWidth: 0 }}
            type="datetime-local"
            value={expires}
            onChange={(e) => setExpires(e.target.value)}
          />
          {expires && (
            <button
              type="button"
              className="btn btn-xs"
              title={t('inspector.clearExpiryTitle')}
              onClick={clearExpiryNow}
            >
              <X size={12} /> {t('common.reset')}
            </button>
          )}
        </div>
      </div>
      <div className="field">
        <label>{t('inspector.lblRotationUrl')}</label>
        <input
          className="input"
          placeholder={proxy.has_rotation_url ? t('inspector.rotUrlSetPlaceholder') : 'https://...'}
          value={rotUrl}
          onChange={(e) => setRotUrl(e.target.value)}
        />
      </div>
      <div className="row-flex" style={{ justifyContent: 'space-between', marginTop: 4 }}>
        <button
          type="button"
          className="btn btn-xs btn-danger"
          onClick={async () => {
            try {
              await api.deleteProxy(proxy.id);
              onToast(t('proxies.toastDeletedOne', { label: proxy.label }));
              onClose();
              onRefresh();
            } catch (e) {
              onToast(t('common.error', { message: localizeApiError(e, t) }));
            }
          }}
        >
          <Trash2 size={12} /> {t('common.delete')}
        </button>
        <button type="button" className="btn btn-xs btn-primary" onClick={saveEdit}>
          {t('common.save')}
        </button>
      </div>
    </div>
  );
}

export function ProxyInspectorDrawer({
  proxy,
  boundSlots,
  isChecking,
  onClose,
  onCheck,
  onSwapAll,
  onRotate,
  onReveal,
  onRefresh,
  onToast,
}: DrawerProps) {
  const { t } = useI18n();
  return (
    <aside className="inspector" aria-label={t('inspector.ariaLabel')}>
      <div className="inspector-header">
        <div style={{ flex: 1, minWidth: 0 }}>
          <div className="row-flex" style={{ gap: 7, flexWrap: 'nowrap' }}>
            <StatusDot status={proxy.status} t={t} />
            <strong
              title={proxy.label}
              style={{
                fontSize: 13.5,
                minWidth: 0,
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
              }}
            >
              {proxy.label}
            </strong>
          </div>
          <div
            className="mono muted"
            title={`${proxy.protocol}://${proxy.host}:${proxy.port}`}
            style={{
              fontSize: 11.5,
              marginTop: 2,
              overflow: 'hidden',
              textOverflow: 'ellipsis',
              whiteSpace: 'nowrap',
            }}
          >
            {proxy.protocol}://{proxy.host}:{proxy.port}
          </div>
          <div
            className="muted"
            title={kindLabel(proxy.kind, t)}
            style={{
              fontSize: 11.5,
              marginTop: 1,
              overflow: 'hidden',
              textOverflow: 'ellipsis',
              whiteSpace: 'nowrap',
            }}
          >
            {kindLabel(proxy.kind, t)}
          </div>
        </div>
        <button
          type="button"
          className="btn-icon"
          onClick={onClose}
          title={t('inspector.closeEscTitle')}
        >
          <X size={15} />
        </button>
      </div>

      <div className="inspector-body">
        <div className="row-flex">
          <button type="button" className="btn btn-xs" disabled={isChecking} onClick={onCheck}>
            <RefreshCw size={12} className={isChecking ? 'pm-spin' : undefined} />{' '}
            {isChecking ? t('inspector.btnChecking') : t('inspector.btnCheck')}
          </button>
          <button type="button" className="btn btn-xs" onClick={onSwapAll}>
            <ArrowLeftRight size={12} /> {t('inspector.btnHotSwap')}
          </button>
          {proxy.has_rotation_url && (
            <button type="button" className="btn btn-xs" onClick={onRotate}>
              <RotateCw size={12} /> {t('inspector.btnRotateIp')}
            </button>
          )}
          <button type="button" className="btn btn-xs" onClick={onReveal}>
            <Eye size={12} /> {t('inspector.btnSecret')}
          </button>
        </div>

        <InspectorNetworkSection proxy={proxy} />
        <InspectorShardXSection proxy={proxy} onRefresh={onRefresh} onToast={onToast} />
        <InspectorSlotsSection proxy={proxy} boundSlots={boundSlots} onToast={onToast} />
        <InspectorDomainsSection proxy={proxy} onRefresh={onRefresh} onToast={onToast} />
        <InspectorEditForm
          proxy={proxy}
          onClose={onClose}
          onRefresh={onRefresh}
          onToast={onToast}
        />
      </div>
    </aside>
  );
}
