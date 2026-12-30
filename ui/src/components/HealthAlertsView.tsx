import { useMemo, useState } from 'react';
import { Check, CheckCheck, Unlock } from 'lucide-react';
import { api } from '../api';
import {
  localizeAlert,
  localizeApiError,
  localizeEventDetail,
  localizeEventType,
} from '../i18n/backend';
import { useI18n } from '../i18n/context';
import { formatDateTime, formatTime } from '../i18n/format';
import type { TranslateFn, Locale } from '../i18n';
import type { AlertView, DomainHealthState, DomainHealthView, EventLogEntry, ProxyView } from '../types';
import { CountryFlag } from './CountryFlag';

interface Props {
  alerts: AlertView[];
  proxies: ProxyView[];
  activity: EventLogEntry[];
  onRefresh: () => void;
  onToast: (msg: string) => void;
}

export function HealthAlertsView({ alerts, proxies, activity, onRefresh, onToast }: Props) {
  const { locale, t, tp } = useI18n();
  const [showAcked, setShowAcked] = useState(false);

  const proxyById = useMemo(() => {
    const map = new Map<string, ProxyView>();
    for (const p of proxies) map.set(p.id, p);
    return map;
  }, [proxies]);

  const domainRows = useMemo(
    () => proxies.flatMap((p) => p.domain_health.map((d) => ({ proxy: p, health: d }))),
    [proxies]
  );

  const openAlertsCount = useMemo(
    () => alerts.filter((a) => !a.acknowledged).length,
    [alerts]
  );

  const visibleAlerts = useMemo(
    () => (showAcked ? alerts : alerts.filter((a) => !a.acknowledged)),
    [alerts, showAcked]
  );

  const handleAckAll = async () => {
    try {
      const res = await api.ackAllAlerts();
      onToast(tp('health.toastDismissedAll', res.acknowledged));
      onRefresh();
    } catch (e) {
      onToast(t('common.error', { message: localizeApiError(e, t) }));
    }
  };

  return (
    <>
      <header className="command-bar">
        <div className="command-left">
          <span className="page-title">{t('health.title')}</span>
          <span className="muted" style={{ fontSize: 12 }}>
            {tp('health.activeAlertsCount', openAlertsCount)} ·{' '}
            {tp('health.domainRecordsCount', domainRows.length)}
          </span>
        </div>
      </header>

      <div className="scroll-pane">
        <section className="surface-card">
          <div className="surface-card-head">
            <div className="row-flex" style={{ gap: 8 }}>
              <strong style={{ fontSize: 12.5 }}>{t('health.alertsTitle')}</strong>
              {openAlertsCount > 0 && <span className="pill pill-amber">{openAlertsCount}</span>}
            </div>
            <div className="row-flex" style={{ gap: 8 }}>
              <label
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 6,
                  fontSize: 11.5,
                  color: 'var(--text-sec)',
                  cursor: 'pointer',
                }}
              >
                <input
                  type="checkbox"
                  checked={showAcked}
                  onChange={(e) => setShowAcked(e.target.checked)}
                />
                {t('health.showDismissed', { count: alerts.length - openAlertsCount })}
              </label>
              {openAlertsCount > 0 && (
                <button type="button" className="btn btn-xs" onClick={handleAckAll}>
                  <CheckCheck size={12} /> {t('health.dismissAllBtn')}
                </button>
              )}
            </div>
          </div>

          {visibleAlerts.length === 0 ? (
            <div className="surface-card-body muted">
              {alerts.length === 0 ? t('health.emptyNoIssues') : t('health.emptyAllDismissed')}
            </div>
          ) : (
            <table className="data-grid">
              <thead>
                <tr>
                  <th style={{ width: 96 }}>{t('health.colSeverity')}</th>
                  <th style={{ width: 155 }}>{t('health.colIssue')}</th>
                  <th>{t('health.colDetails')}</th>
                  <th style={{ width: 156 }}>{t('health.colTime')}</th>
                  <th style={{ width: 156, textAlign: 'right' }}></th>
                </tr>
              </thead>
              <tbody>
                {visibleAlerts.map((a) => {
                  const prx = a.proxy_id ? proxyById.get(a.proxy_id) : undefined;
                  const activeDomainHealth =
                    prx && a.domain_key
                      ? prx.domain_health.find((d) => d.domain_key === a.domain_key)
                      : undefined;
                  const stillBanned = activeDomainHealth?.state === 'banned';
                  const formatted = localizeAlert(a, t, prx);

                  return (
                    <tr
                      key={a.id}
                      style={{ opacity: a.acknowledged ? 0.5 : 1, cursor: 'default' }}
                    >
                      <td>
                        <span
                          className={`pill ${
                            a.severity === 'critical'
                              ? 'pill-red'
                              : a.severity === 'warning'
                              ? 'pill-amber'
                              : 'pill-blue'
                          }`}
                        >
                          {severityLabel(a.severity, t)}
                        </span>
                      </td>
                      <td style={{ fontWeight: 500 }}>{alertKindLabel(a.kind, t)}</td>
                      <td style={{ whiteSpace: 'normal', paddingTop: 8, paddingBottom: 8 }}>
                        {prx && (
                          <div className="row-flex" style={{ gap: 6, marginBottom: 3 }}>
                            {prx.intel?.country_code && (
                              <CountryFlag code={prx.intel.country_code} />
                            )}
                            <span className="mono" style={{ fontSize: 12, fontWeight: 500 }}>
                              {prx.host}:{prx.port}
                            </span>
                            {a.domain_key && (
                              <span className="pill mono" style={{ fontSize: 11 }}>
                                {a.domain_key}
                              </span>
                            )}
                            {a.kind === 'domain_banned' && !stillBanned && (
                              <span
                                className="pill pill-green"
                                style={{ fontSize: 11 }}
                                title={t('health.pauseExpiredTitle')}
                              >
                                {t('health.pauseExpiredBadge')}
                              </span>
                            )}
                          </div>
                        )}
                        <div style={{ fontSize: 12.5 }}>{formatted.title}</div>
                        {formatted.hint && (
                          <div className="muted" style={{ fontSize: 11.5, marginTop: 2 }}>
                            {formatted.hint}
                          </div>
                        )}
                      </td>
                      <td className="mono muted" style={{ fontSize: 11.5 }}>
                        {formatDateTime(a.created_at, locale)}
                      </td>
                      <td style={{ textAlign: 'right' }}>
                        <div className="row-flex" style={{ justifyContent: 'flex-end', gap: 5 }}>
                          {stillBanned && prx && a.domain_key && (
                            <button
                              type="button"
                              className="btn btn-xs"
                              onClick={async () => {
                                await api.unbanDomain(prx.id, a.domain_key!);
                                onToast(t('health.toastUnbanned', { domain: a.domain_key! }));
                                onRefresh();
                              }}
                            >
                              <Unlock size={11} /> {t('health.unbanBtn')}
                            </button>
                          )}
                          {!a.acknowledged && (
                            <button
                              type="button"
                              className="btn btn-xs"
                              onClick={async () => {
                                await api.ackAlert(a.id);
                                onToast(t('health.toastDismissed'));
                                onRefresh();
                              }}
                            >
                              <Check size={11} /> {t('health.dismissBtn')}
                            </button>
                          )}
                        </div>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </section>

        <section className="surface-card">
          <div className="surface-card-head">
            <strong style={{ fontSize: 12.5 }}>{t('health.domainHealthTitle')}</strong>
            <span className="muted" style={{ fontSize: 11.5 }}>
              {t('health.domainHealthHint')}
            </span>
          </div>
          {domainRows.length === 0 ? (
            <div className="surface-card-body muted">{t('health.domainHealthEmpty')}</div>
          ) : (
            <table className="data-grid">
              <thead>
                <tr>
                  <th>{t('health.colProxy')}</th>
                  <th>{t('health.colDomain')}</th>
                  <th>{t('health.colStatus')}</th>
                  <th title={t('health.colCountersTitle')}>L4 / 403 / 429 / 200</th>
                  <th>{t('health.colPingEwma')}</th>
                  <th>{t('health.colLastCode')}</th>
                  <th style={{ width: 96 }}></th>
                </tr>
              </thead>
              <tbody>
                {domainRows.map(({ proxy, health }) => {
                  const st = domainStateMeta(health, locale, t);
                  return (
                    <tr key={`${proxy.id}:${health.domain_key}`} style={{ cursor: 'default' }}>
                      <td>
                        <div className="row-flex" style={{ gap: 6 }}>
                          {proxy.intel?.country_code && (
                            <CountryFlag code={proxy.intel.country_code} />
                          )}
                          <span className="mono">
                            {proxy.host}:{proxy.port}
                          </span>
                        </div>
                      </td>
                      <td className="mono">{health.domain_key}</td>
                      <td>
                        <span className={`pill ${st.pillClass}`} title={st.tooltip}>
                          {st.label}
                        </span>
                      </td>
                      <td className="mono">
                        {health.l4_errors_1h} / {health.l7_403_1h} / {health.l7_429_1h} /{' '}
                        {health.l7_200_1h}
                      </td>
                      <td className="mono">
                        {health.ewma_latency_ms != null
                          ? `${Math.round(health.ewma_latency_ms)} ${t('unit.ms')}`
                          : '—'}
                      </td>
                      <td className="mono muted">{health.last_error_code ?? '—'}</td>
                      <td style={{ textAlign: 'right' }}>
                        {health.state !== 'healthy' && (
                          <button
                            type="button"
                            className="btn btn-xs"
                            onClick={async () => {
                              await api.unbanDomain(proxy.id, health.domain_key);
                              onToast(t('health.toastUnbanned', { domain: health.domain_key }));
                              onRefresh();
                            }}
                          >
                            <Unlock size={11} /> {health.state === 'banned' ? t('health.unbanBtn') : t('common.reset')}
                          </button>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </section>

        <section className="surface-card">
          <div className="surface-card-head">
            <strong style={{ fontSize: 12.5 }}>{t('health.activityTitle')}</strong>
          </div>
          <table className="data-grid">
            <thead>
              <tr>
                <th style={{ width: 168 }}>{t('health.colTime')}</th>
                <th style={{ width: 180 }}>{t('health.colEvent')}</th>
                <th>{t('health.colDetail')}</th>
              </tr>
            </thead>
            <tbody>
              {activity.map((ev) => (
                <tr key={ev.id} style={{ cursor: 'default' }}>
                  <td className="mono muted" style={{ fontSize: 11.5 }}>
                    {formatDateTime(ev.created_at, locale)}
                  </td>
                  <td style={{ fontWeight: 500 }}>{localizeEventType(ev.event_type, t)}</td>
                  <td style={{ whiteSpace: 'normal' }}>{localizeEventDetail(ev, t, tp)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      </div>
    </>
  );
}

function severityLabel(sev: AlertView['severity'], t: TranslateFn): string {
  switch (sev) {
    case 'critical':
      return t('severity.critical');
    case 'warning':
      return t('severity.warning');
    default:
      return t('severity.info');
  }
}

function alertKindLabel(kind: string, t: TranslateFn): string {
  switch (kind) {
    case 'domain_banned':
      return t('alertKind.domain_banned');
    case 'payment_required':
      return t('alertKind.payment_required');
    case 'expired':
      return t('alertKind.expired');
    case 'expiring_soon':
      return t('alertKind.expiring_soon');
    case 'low_balance':
      return t('alertKind.low_balance');
    case 'domain_collision':
      return t('alertKind.domain_collision');
    default:
      return kind;
  }
}

function domainStateMeta(
  h: DomainHealthView,
  locale: Locale,
  t: TranslateFn
): {
  label: string;
  pillClass: string;
  tooltip: string;
} {
  const stats = `403: ${h.l7_403_1h}, 429: ${h.l7_429_1h}, L4: ${h.l4_errors_1h}, 200: ${h.l7_200_1h}`;
  switch (h.state as DomainHealthState) {
    case 'healthy':
      return {
        label: t('domainState.healthy'),
        pillClass: 'pill-green',
        tooltip: t('health.tooltipHealthy', { stats }),
      };
    case 'degraded':
      return {
        label: t('domainState.degraded'),
        pillClass: 'pill-amber',
        tooltip: t('health.tooltipDegraded', { stats }),
      };
    case 'half_open':
      return {
        label: t('domainState.half_open'),
        pillClass: 'pill-amber',
        tooltip: t('health.tooltipHalfOpen', { stats }),
      };
    case 'banned': {
      const until = h.banned_until
        ? t('health.tooltipBannedUntil', { time: formatTime(h.banned_until, locale) })
        : '';
      return {
        label: t('domainState.banned'),
        pillClass: 'pill-red',
        tooltip: t('health.tooltipBanned', { until, stats }),
      };
    }
  }
}
