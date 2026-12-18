import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Activity,
  Copy,
  Database,
  Hash,
  Layers,
  Server,
  Settings,
  Terminal,
} from 'lucide-react';
import { api } from './api';
import { HealthAlertsView } from './components/HealthAlertsView';
import { IntegrationView } from './components/IntegrationView';
import { PrismLogo } from './components/PrismLogo';
import { ProvidersView } from './components/ProvidersView';
import { ProxiesView } from './components/ProxiesView';
import { SettingsView } from './components/SettingsView';
import { SlotsView } from './components/SlotsView';
import { localizeAlert, localizeApiError } from './i18n/backend';
import { useI18n } from './i18n/context';
import { formatBytes } from './i18n/format';
import type {
  AlertView,
  CheckProgressEvent,
  EventLogEntry,
  ProjectView,
  ProviderView,
  ProxyView,
  SlotView,
  SummaryResponse,
} from './types';

type Tab = 'proxies' | 'slots' | 'health' | 'integration' | 'providers' | 'settings';

const TAB_TO_PATH: Record<Tab, string> = {
  proxies: '/proxies',
  slots: '/slots',
  health: '/health',
  integration: '/integration',
  providers: '/providers',
  settings: '/settings',
};

function parseRouteFromLocation(): { tab: Tab; tag: string | null } {
  const path = window.location.pathname.replace(/\/+$/, '') || '/';
  const params = new URLSearchParams(window.location.search);
  const tag = params.get('tag')?.trim() || null;

  switch (path) {
    case '/slots':
      return { tab: 'slots', tag: null };
    case '/health':
      return { tab: 'health', tag: null };
    case '/integration':
      return { tab: 'integration', tag: null };
    case '/providers':
      return { tab: 'providers', tag: null };
    case '/settings':
      return { tab: 'settings', tag: null };
    case '/proxies':
    case '/':
    default:
      return { tab: 'proxies', tag };
  }
}

export function App() {
  const { t } = useI18n();
  const tRef = useRef(t);
  tRef.current = t;

  const initialRoute = useMemo(() => parseRouteFromLocation(), []);
  const [tab, setTab] = useState<Tab>(initialRoute.tab);
  const [activeTag, setActiveTag] = useState<string | null>(initialRoute.tag);

  const navigate = useCallback((nextTab: Tab, nextTag: string | null = null) => {
    setTab(nextTab);
    setActiveTag(nextTab === 'proxies' ? nextTag : null);
    const basePath = TAB_TO_PATH[nextTab];
    const url =
      nextTab === 'proxies' && nextTag
        ? `${basePath}?tag=${encodeURIComponent(nextTag)}`
        : basePath;
    if (window.location.pathname + window.location.search !== url) {
      window.history.pushState(null, '', url);
    }
  }, []);

  useEffect(() => {
    const onPopState = () => {
      const next = parseRouteFromLocation();
      setTab(next.tab);
      setActiveTag(next.tag);
    };
    window.addEventListener('popstate', onPopState);
    return () => window.removeEventListener('popstate', onPopState);
  }, []);

  // Global tab navigation shortcuts: Alt+1 .. Alt+6
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
      const map: Record<string, Tab> = {
        '1': 'proxies',
        '2': 'slots',
        '3': 'health',
        '4': 'integration',
        '5': 'providers',
        '6': 'settings',
      };
      const target = map[e.key];
      if (target) {
        e.preventDefault();
        navigate(target, null);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [navigate]);

  const [summary, setSummary] = useState<SummaryResponse | null>(null);
  const [proxies, setProxies] = useState<ProxyView[]>([]);
  const [projects, setProjects] = useState<ProjectView[]>([]);
  const [providers, setProviders] = useState<ProviderView[]>([]);
  const [slots, setSlots] = useState<SlotView[]>([]);
  const [alerts, setAlerts] = useState<AlertView[]>([]);
  const [activity, setActivity] = useState<EventLogEntry[]>([]);
  const [toast, setToast] = useState<string | null>(null);

  const [liveProgress, setLiveProgress] = useState<Record<string, CheckProgressEvent>>({});
  const [checkBanner, setCheckBanner] = useState<{ completed: number; total: number } | null>(null);
  const pendingRef = useRef<Map<string, CheckProgressEvent>>(new Map());
  const rafRef = useRef<number | null>(null);

  const showToast = useCallback((msg: string) => {
    setToast(msg);
  }, []);

  useEffect(() => {
    if (!toast) return;
    const timer = setTimeout(() => setToast(null), 3500);
    return () => clearTimeout(timer);
  }, [toast]);

  // Uses tRef so switching language never re-fetches or drops SSE connections.
  const refreshAll = useCallback(async () => {
    try {
      const [sum, prx, prj, prov, sl, al, act] = await Promise.all([
        api.getSummary(),
        api.listProxies(),
        api.listProjects(),
        api.listProviders(),
        api.listSlots(),
        api.listAlerts(false),
        api.listActivity(80),
      ]);
      setSummary(sum);
      setProxies(prx.proxies);
      setProjects(prj.projects);
      setProviders(prov.providers);
      setSlots(sl.slots);
      setAlerts(al.alerts);
      setActivity(act.events);
    } catch (e) {
      const tr = tRef.current;
      showToast(tr('nav.serverUnreachable', { message: localizeApiError(e, tr) }));
    }
  }, [showToast]);

  useEffect(() => {
    refreshAll();
    const poll = setInterval(refreshAll, 15000);
    return () => clearInterval(poll);
  }, [refreshAll]);

  useEffect(() => {
    const es = new EventSource('/api/v1/events');
    let reloadTimer: ReturnType<typeof setTimeout> | null = null;

    const flushRaf = () => {
      rafRef.current = null;
      if (pendingRef.current.size === 0) return;
      const batch = Array.from(pendingRef.current.values());
      pendingRef.current.clear();
      setLiveProgress((prev) => {
        const next = { ...prev };
        let last: CheckProgressEvent | null = null;
        for (const ev of batch) {
          next[ev.proxy_id] = ev;
          last = ev;
        }
        if (last) {
          setCheckBanner(
            last.completed >= last.total
              ? null
              : { completed: last.completed, total: last.total }
          );
        }
        return next;
      });
    };

    es.onmessage = (e) => {
      try {
        const msg = JSON.parse(e.data);
        if (msg.type === 'check_progress') {
          const ev = msg as CheckProgressEvent & { type: string };
          pendingRef.current.set(ev.proxy_id, ev);
          if (rafRef.current === null) {
            rafRef.current = requestAnimationFrame(flushRaf);
          }
          if (ev.completed >= ev.total) {
            if (reloadTimer) clearTimeout(reloadTimer);
            reloadTimer = setTimeout(() => {
              setLiveProgress({});
              refreshAll();
            }, 350);
          }
        } else if (msg.type === 'data_changed' || msg.type === 'snapshot_updated') {
          if (reloadTimer) clearTimeout(reloadTimer);
          reloadTimer = setTimeout(refreshAll, 250);
        } else if (msg.type === 'alert_created') {
          const tr = tRef.current;
          const localized = localizeAlert(
            {
              kind: msg.kind ?? '',
              message: msg.message ?? '',
              message_code: msg.message_code,
              message_params: msg.message_params,
            },
            tr
          );
          showToast(tr('nav.alertToast', { message: localized.title }));
          refreshAll();
        }
      } catch {
        // ignore heartbeat
      }
    };

    return () => {
      es.close();
      if (rafRef.current !== null) cancelAnimationFrame(rafRef.current);
      if (reloadTimer) clearTimeout(reloadTimer);
    };
  }, [refreshAll, showToast]);

  const tagCounts = useMemo(() => {
    const map = new Map<string, number>();
    for (const p of proxies) {
      for (const tag of p.tags) {
        map.set(tag, (map.get(tag) ?? 0) + 1);
      }
    }
    return Array.from(map.entries()).sort((a, b) => a[0].localeCompare(b[0]));
  }, [proxies]);

  const s = summary?.summary;
  const unacked = s?.unacknowledged_alerts ?? 0;
  const dpDot =
    (s?.dead_or_payment_proxies ?? 0) > 0
      ? 'dot-red'
      : (s?.degraded_proxies ?? 0) > 0 || unacked > 0
      ? 'dot-amber'
      : 'dot-green';

  return (
    <div className="workspace">
      <aside className="sidebar">
        <div className="sidebar-brand">
          <PrismLogo size={22} />
          <span className="sidebar-brand-title">proxy-manager</span>
          <span className="sidebar-brand-ver mono">v0.1</span>
        </div>

        <nav className="sidebar-section" aria-label={t('nav.ariaLabel')}>
          <button
            type="button"
            className={`nav-item ${tab === 'proxies' && !activeTag ? 'active' : ''}`}
            onClick={() => navigate('proxies', null)}
          >
            <Server size={15} />
            <span>{t('nav.proxies')}</span>
            <span className="nav-count">{s?.total_proxies ?? 0}</span>
          </button>
          <button
            type="button"
            className={`nav-item ${tab === 'slots' ? 'active' : ''}`}
            onClick={() => navigate('slots')}
          >
            <Layers size={15} />
            <span>{t('nav.slots')}</span>
            <span className="nav-count">{s?.total_slots ?? 0}</span>
          </button>
          <button
            type="button"
            className={`nav-item ${tab === 'health' ? 'active' : ''}`}
            onClick={() => navigate('health')}
          >
            <Activity size={15} />
            <span>{t('nav.health')}</span>
            {unacked > 0 ? (
              <span className="nav-alert-pill">{unacked}</span>
            ) : (
              <span className="nav-count">0</span>
            )}
          </button>
          <button
            type="button"
            className={`nav-item ${tab === 'integration' ? 'active' : ''}`}
            onClick={() => navigate('integration')}
          >
            <Terminal size={15} />
            <span>{t('nav.integration')}</span>
          </button>
          <button
            type="button"
            className={`nav-item ${tab === 'providers' ? 'active' : ''}`}
            onClick={() => navigate('providers')}
          >
            <Database size={15} />
            <span>{t('nav.providers')}</span>
            {providers.length > 0 && <span className="nav-count">{providers.length}</span>}
          </button>
          <button
            type="button"
            className={`nav-item ${tab === 'settings' ? 'active' : ''}`}
            onClick={() => navigate('settings')}
          >
            <Settings size={15} />
            <span>{t('nav.settings')}</span>
          </button>
        </nav>

        {tagCounts.length > 0 && (
          <div className="sidebar-tags">
            <div className="sidebar-label">{t('nav.poolTags')}</div>
            {tagCounts.map(([tag, count]) => (
              <button
                key={tag}
                type="button"
                className={`nav-item ${tab === 'proxies' && activeTag === tag ? 'active' : ''}`}
                onClick={() => navigate('proxies', activeTag === tag ? null : tag)}
              >
                <Hash size={13} className="muted" />
                <span style={{ overflow: 'hidden', textOverflow: 'ellipsis' }}>{tag}</span>
                <span className="nav-count">{count}</span>
              </button>
            ))}
          </div>
        )}

        <div className="sidebar-footer">
          <button
            type="button"
            className="dp-status-btn mono"
            title={t('nav.copyDataPlaneTitle')}
            onClick={() => {
              const addr = summary?.proxy_bind ?? '127.0.0.1:1080';
              navigator.clipboard.writeText(addr);
              showToast(t('nav.copiedAddress', { addr }));
            }}
          >
            <span className={`dot ${dpDot}`} />
            <span style={{ flex: 1, overflow: 'hidden', textOverflow: 'ellipsis' }}>
              {summary?.proxy_bind ?? '127.0.0.1:1080'}
            </span>
            <Copy size={11} className="muted" />
          </button>
          <div className="sidebar-metrics mono">
            <span>
              {t('nav.metricLive')} <strong>{s?.active_proxies ?? 0}/{s?.total_proxies ?? 0}</strong>
            </span>
            <span>
              {t('nav.metricTunnels')} <strong>{s?.active_tunnels ?? 0}</strong>
            </span>
            <span>
              {t('nav.metricFailovers')} <strong>{s?.preflight_failovers_total ?? 0}</strong>
            </span>
            <span>
              {t('nav.metricTraffic')}{' '}
              <strong>
                {formatBytes((s?.bytes_in_total ?? 0) + (s?.bytes_out_total ?? 0), t)}
              </strong>
            </span>
          </div>
        </div>
      </aside>

      <main className="main-area">
        {tab === 'proxies' && (
          <ProxiesView
            proxies={proxies}
            slots={slots}
            feedsLoaded={Boolean(
              summary &&
                (summary.feeds.ipsum_entries > 0 ||
                  summary.feeds.vpn_cidrs > 0 ||
                  summary.feeds.datacenter_cidrs > 0)
            )}
            activeTag={activeTag}
            onClearTag={() => navigate('proxies', null)}
            liveProgress={liveProgress}
            checkBanner={checkBanner}
            onRefresh={refreshAll}
            onToast={showToast}
          />
        )}
        {tab === 'slots' && (
          <SlotsView
            projects={projects}
            slots={slots}
            proxies={proxies}
            onRefresh={refreshAll}
            onToast={showToast}
          />
        )}
        {tab === 'health' && (
          <HealthAlertsView
            alerts={alerts}
            proxies={proxies}
            activity={activity}
            onRefresh={refreshAll}
            onToast={showToast}
          />
        )}
        {tab === 'integration' && (
          <IntegrationView summary={summary} onToast={showToast} />
        )}
        {tab === 'providers' && (
          <ProvidersView
            summary={summary}
            providers={providers}
            onRefresh={refreshAll}
            onToast={showToast}
          />
        )}
        {tab === 'settings' && <SettingsView onToast={showToast} />}
      </main>

      {toast && (
        <div role="status" aria-live="polite" className="toast">
          {toast}
        </div>
      )}
    </div>
  );
}
