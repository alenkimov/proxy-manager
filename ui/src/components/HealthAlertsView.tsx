import { Check, Unlock } from 'lucide-react';
import { api } from '../api';
import type { AlertView, EventLogEntry, ProxyView } from '../types';

interface Props {
  alerts: AlertView[];
  proxies: ProxyView[];
  activity: EventLogEntry[];
  onRefresh: () => void;
  onToast: (msg: string) => void;
}

export function HealthAlertsView({ alerts, proxies, activity, onRefresh, onToast }: Props) {
  const domainRows = proxies.flatMap((p) =>
    p.domain_health.map((d) => ({ proxy: p, health: d }))
  );

  return (
    <>
      <header className="command-bar">
        <div className="command-left">
          <span className="page-title">Здоровье и алерты</span>
          <span className="muted" style={{ fontSize: 12 }}>
            {alerts.filter((a) => !a.acknowledged).length} активных алертов · {domainRows.length}{' '}
            доменных записей
          </span>
        </div>
      </header>

      <div className="scroll-pane">
        <section className="surface-card">
          <div className="surface-card-head">
            <strong style={{ fontSize: 12.5 }}>Алерты</strong>
          </div>
          {alerts.length === 0 ? (
            <div className="surface-card-body muted">Активных алертов нет.</div>
          ) : (
            <table className="data-grid">
              <thead>
                <tr>
                  <th>Уровень</th>
                  <th>Тип</th>
                  <th>Сообщение</th>
                  <th>Время</th>
                  <th style={{ width: 70 }}></th>
                </tr>
              </thead>
              <tbody>
                {alerts.map((a) => (
                  <tr key={a.id} style={{ opacity: a.acknowledged ? 0.45 : 1, cursor: 'default' }}>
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
                        {a.severity}
                      </span>
                    </td>
                    <td className="mono">{a.kind}</td>
                    <td style={{ whiteSpace: 'normal' }}>{a.message}</td>
                    <td className="mono muted" style={{ fontSize: 11.5 }}>
                      {new Date(a.created_at).toLocaleString()}
                    </td>
                    <td style={{ textAlign: 'right' }}>
                      {!a.acknowledged && (
                        <button
                          type="button"
                          className="btn btn-xs"
                          onClick={async () => {
                            await api.ackAlert(a.id);
                            onToast('Алерт подтверждён');
                            onRefresh();
                          }}
                        >
                          <Check size={11} /> Ack
                        </button>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </section>

        <section className="surface-card">
          <div className="surface-card-head">
            <strong style={{ fontSize: 12.5 }}>Пер-доменная матрица здоровья</strong>
          </div>
          {domainRows.length === 0 ? (
            <div className="surface-card-body muted">
              Пока нет доменной статистики. Запусти Tier 3 чек или подключи L7 телеметрию клиентов.
            </div>
          ) : (
            <table className="data-grid">
              <thead>
                <tr>
                  <th>Прокси</th>
                  <th>Домен</th>
                  <th>Статус</th>
                  <th>L4 / 403 / 429 / 200</th>
                  <th>EWMA</th>
                  <th>Последняя ошибка</th>
                  <th style={{ width: 96 }}></th>
                </tr>
              </thead>
              <tbody>
                {domainRows.map(({ proxy, health }) => (
                  <tr key={`${proxy.id}:${health.domain_key}`} style={{ cursor: 'default' }}>
                    <td>{proxy.label}</td>
                    <td className="mono">{health.domain_key}</td>
                    <td>
                      <span
                        className={`pill ${
                          health.state === 'banned'
                            ? 'pill-red'
                            : health.state === 'healthy'
                            ? 'pill-green'
                            : 'pill-amber'
                        }`}
                      >
                        {health.state}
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
                            onToast(`Разбанен ${health.domain_key}`);
                            onRefresh();
                          }}
                        >
                          <Unlock size={11} /> Разбанить
                        </button>
                      )}
                    </td>
                  </tr>
                ))}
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
