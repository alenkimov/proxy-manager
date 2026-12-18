import { useMemo, useState } from 'react';
import { Check, CheckCheck, Unlock } from 'lucide-react';
import { api } from '../api';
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
      onToast(`Скрыто уведомлений: ${res.acknowledged}`);
      onRefresh();
    } catch (e) {
      onToast(`Ошибка: ${(e as Error).message}`);
    }
  };

  return (
    <>
      <header className="command-bar">
        <div className="command-left">
          <span className="page-title">Здоровье и алерты</span>
          <span className="muted" style={{ fontSize: 12 }}>
            {openAlertsCount} активных · {domainRows.length} доменных записей
          </span>
        </div>
      </header>

      <div className="scroll-pane">
        <section className="surface-card">
          <div className="surface-card-head">
            <div className="row-flex" style={{ gap: 8 }}>
              <strong style={{ fontSize: 12.5 }}>Уведомления</strong>
              {openAlertsCount > 0 && <span className="pill pill-amber">{openAlertsCount}</span>}
            </div>
            <div className="row-flex" style={{ gap: 8 }}>
              <label style={{ display: 'flex', alignItems: 'center', gap: 6, fontSize: 11.5, color: 'var(--text-sec)', cursor: 'pointer' }}>
                <input
                  type="checkbox"
                  checked={showAcked}
                  onChange={(e) => setShowAcked(e.target.checked)}
                />
                Показать скрытые ({alerts.length - openAlertsCount})
              </label>
              {openAlertsCount > 0 && (
                <button type="button" className="btn btn-xs" onClick={handleAckAll}>
                  <CheckCheck size={12} /> Скрыть все
                </button>
              )}
            </div>
          </div>

          {visibleAlerts.length === 0 ? (
            <div className="surface-card-body muted">
              {alerts.length === 0
                ? 'Проблем не зафиксировано — все прокси работают штатно.'
                : 'Активных уведомлений нет. Включи «Показать скрытые», чтобы посмотреть историю.'}
            </div>
          ) : (
            <table className="data-grid">
              <thead>
                <tr>
                  <th style={{ width: 96 }}>Уровень</th>
                  <th style={{ width: 155 }}>Что случилось</th>
                  <th>Прокси / детали</th>
                  <th style={{ width: 136 }}>Время</th>
                  <th style={{ width: 150, textAlign: 'right' }}></th>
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
                  const formatted = formatHumanAlert(a, prx);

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
                          {severityLabel(a.severity)}
                        </span>
                      </td>
                      <td style={{ fontWeight: 500 }}>{alertKindLabel(a.kind)}</td>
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
                              <span className="pill mono" style={{ fontSize: 10.5 }}>
                                {a.domain_key}
                              </span>
                            )}
                            {a.kind === 'domain_banned' && !stillBanned && (
                              <span
                                className="pill pill-green"
                                style={{ fontSize: 10 }}
                                title="15-минутная пауза уже истекла, прокси снова доступен для этого домена"
                              >
                                пауза прошла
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
                        {new Date(a.created_at).toLocaleString()}
                      </td>
                      <td style={{ textAlign: 'right' }}>
                        <div className="row-flex" style={{ justifyContent: 'flex-end', gap: 5 }}>
                          {stillBanned && prx && a.domain_key && (
                            <button
                              type="button"
                              className="btn btn-xs"
                              onClick={async () => {
                                await api.unbanDomain(prx.id, a.domain_key!);
                                onToast(`Пауза снята для ${a.domain_key}`);
                                onRefresh();
                              }}
                            >
                              <Unlock size={11} /> Разбанить
                            </button>
                          )}
                          {!a.acknowledged && (
                            <button
                              type="button"
                              className="btn btn-xs"
                              onClick={async () => {
                                await api.ackAlert(a.id);
                                onToast('Уведомление скрыто');
                                onRefresh();
                              }}
                            >
                              <Check size={11} /> Скрыть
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
            <strong style={{ fontSize: 12.5 }}>Здоровье по доменам</strong>
            <span className="muted" style={{ fontSize: 11.5 }}>
              Пер-доменная изоляция: бан на одном сайте не мешает работе на остальных
            </span>
          </div>
          {domainRows.length === 0 ? (
            <div className="surface-card-body muted">
              Пока нет доменной статистики. Запусти Tier 3 чек или подключи L7-телеметрию клиентов.
            </div>
          ) : (
            <table className="data-grid">
              <thead>
                <tr>
                  <th>Прокси</th>
                  <th>Домен</th>
                  <th>Статус</th>
                  <th title="Ошибки L4 / HTTP 403 / HTTP 429 / успешные 200">L4 / 403 / 429 / 200</th>
                  <th>Пинг (EWMA)</th>
                  <th>Последний код</th>
                  <th style={{ width: 96 }}></th>
                </tr>
              </thead>
              <tbody>
                {domainRows.map(({ proxy, health }) => {
                  const st = domainStateMeta(health);
                  return (
                    <tr key={`${proxy.id}:${health.domain_key}`} style={{ cursor: 'default' }}>
                      <td>
                        <div className="row-flex" style={{ gap: 6 }}>
                          {proxy.intel?.country_code && (
                            <CountryFlag code={proxy.intel.country_code} />
                          )}
                          <span className="mono">{proxy.host}:{proxy.port}</span>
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
                          ? `${Math.round(health.ewma_latency_ms)} ms`
                          : '—'}
                      </td>
                      <td className="mono muted">{health.last_error_code ?? '—'}</td>
                      <td style={{ textAlign: 'right' }}>
                        {health.state === 'banned' && (
                          <button
                            type="button"
                            className="btn btn-xs"
                            onClick={async () => {
                              await api.unbanDomain(proxy.id, health.domain_key);
                              onToast(`Пауза снята для ${health.domain_key}`);
                              onRefresh();
                            }}
                          >
                            <Unlock size={11} /> Разбанить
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
            <strong style={{ fontSize: 12.5 }}>Журнал событий</strong>
          </div>
          <table className="data-grid">
            <thead>
              <tr>
                <th style={{ width: 160 }}>Время</th>
                <th style={{ width: 180 }}>Событие</th>
                <th>Детали</th>
              </tr>
            </thead>
            <tbody>
              {activity.map((ev) => (
                <tr key={ev.id} style={{ cursor: 'default' }}>
                  <td className="mono muted" style={{ fontSize: 11.5 }}>
                    {new Date(ev.created_at).toLocaleString()}
                  </td>
                  <td className="mono">{ev.event_type}</td>
                  <td style={{ whiteSpace: 'normal' }}>{ev.detail}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      </div>
    </>
  );
}

function severityLabel(sev: AlertView['severity']): string {
  switch (sev) {
    case 'critical':
      return 'Критично';
    case 'warning':
      return 'Внимание';
    default:
      return 'Инфо';
  }
}

function alertKindLabel(kind: string): string {
  switch (kind) {
    case 'domain_banned':
      return 'Пауза на домене';
    case 'payment_required':
      return 'Оплата (HTTP 402)';
    case 'expired':
      return 'Истёк срок';
    case 'expiring_soon':
      return 'Скоро истекает';
    case 'low_balance':
      return 'Баланс провайдера';
    case 'domain_collision':
      return 'Коллизия домена';
    default:
      return kind;
  }
}

function domainStateMeta(h: DomainHealthView): {
  label: string;
  pillClass: string;
  tooltip: string;
} {
  const stats = `403: ${h.l7_403_1h}, 429: ${h.l7_429_1h}, L4: ${h.l4_errors_1h}, 200: ${h.l7_200_1h}`;
  switch (h.state as DomainHealthState) {
    case 'healthy':
      return {
        label: 'Работает',
        pillClass: 'pill-green',
        tooltip: `Домен работает без проблем (${stats})`,
      };
    case 'degraded':
      return {
        label: 'Ошибки',
        pillClass: 'pill-amber',
        tooltip: `Были ошибки (${stats}), но прокси ещё не на паузе. Станет зелёным после первого 200 OK`,
      };
    case 'half_open':
      return {
        label: 'Проверка',
        pillClass: 'pill-amber',
        tooltip: `Временная пауза истекла — домен ждёт первого успешного запроса (200 OK), чтобы снова стать зелёным (${stats})`,
      };
    case 'banned':
      return {
        label: 'Пауза',
        pillClass: 'pill-red',
        tooltip: `Прокси временно отключён только для этого домена${
          h.banned_until ? ` до ${new Date(h.banned_until).toLocaleTimeString()}` : ''
        } (${stats})`,
      };
  }
}

function formatHumanAlert(
  alert: AlertView,
  proxy?: ProxyView
): { title: string; hint: string | null } {
  // Translate legacy English auto-ban messages cleanly for already-stored DB rows.
  const legacyBan = alert.message.match(
    /^Proxy\s+\S+\s+auto-banned on\s+(\S+)\s+after streak=(\d+)\s+\(([^)]+)\)/i
  );
  if (legacyBan) {
    const [, domain, streak, code] = legacyBan;
    const prettyCode = code.replace(/^http_/, 'HTTP ');
    return {
      title: `Получено ${streak}× ${prettyCode} подряд от ${domain} — домен временно поставлен на паузу`,
      hint: 'Запросы к этому сайту переключены на резервный прокси; все остальные сайты на этом прокси продолжают работать.',
    };
  }

  const cleanMsg =
    proxy && alert.proxy_id
      ? alert.message.replace(alert.proxy_id, `${proxy.host}:${proxy.port}`)
      : alert.message;

  if (alert.kind === 'domain_banned') {
    return {
      title: cleanMsg,
      hint: 'Запросы к этому домену переведены на резерв; остальные сайты не затронуты. Пауза снимается автоматически.',
    };
  }
  if (alert.kind === 'payment_required') {
    return {
      title: cleanMsg,
      hint: 'Проверь баланс или статус заказа у провайдера — трафик этого прокси перенаправлен на резерв.',
    };
  }
  return { title: cleanMsg, hint: null };
}
