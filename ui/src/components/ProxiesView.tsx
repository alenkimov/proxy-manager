import { useDeferredValue, useEffect, useMemo, useRef, useState } from 'react';
import {
  ArrowLeftRight,
  Ban,
  Columns3,
  Copy,
  Eye,
  Plus,
  RefreshCw,
  RotateCw,
  Search,
  ShieldAlert,
  Tag,
  Trash2,
  X,
} from 'lucide-react';
import { api } from '../api';
import type {
  CheckProgressEvent,
  CheckTier,
  ProxyKind,
  ProxyProtocol,
  ProxyStatus,
  ProxyView,
  RevealedProxySecret,
  SlotView,
  SwapPreviewItem,
} from '../types';
import { parseBulkLinesLive } from '../utils/proxyParser';
import { ModalDialog } from './ModalDialog';
import { ProxyBulkEditor } from './ProxyBulkEditor';

interface Props {
  proxies: ProxyView[];
  slots: SlotView[];
  activeTag: string | null;
  onClearTag: () => void;
  liveProgress: Record<string, CheckProgressEvent>;
  checkBanner: { completed: number; total: number } | null;
  onRefresh: () => void;
  onToast: (msg: string) => void;
}

type ColumnKey = 'geo' | 'latency' | 'purity' | 'slots' | 'tags' | 'domains' | 'expires';

const DEFAULT_COLUMNS: Record<ColumnKey, boolean> = {
  geo: true,
  latency: true,
  purity: true,
  slots: true,
  tags: true,
  domains: true,
  expires: true,
};

const COLUMN_LABELS: Record<ColumnKey, string> = {
  geo: 'Exit IP / Geo / ASN',
  latency: 'Пинг',
  purity: 'Чистота IP',
  slots: 'Слоты (1..N)',
  tags: 'Теги',
  domains: 'Домены / Баны',
  expires: 'Истекает',
};

export function ProxiesView({
  proxies,
  slots,
  activeTag,
  onClearTag,
  liveProgress,
  checkBanner,
  onRefresh,
  onToast,
}: Props) {
  const [search, setSearch] = useState('');
  const [statusFilter, setStatusFilter] = useState<'all' | 'active' | 'degraded' | 'dead' | 'banned'>(
    'all'
  );
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [inspectedId, setInspectedId] = useState<string | null>(null);
  const lastClickIndexRef = useRef<number | null>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);

  // Octo-style customizable columns persisted in localStorage
  const [columns, setColumns] = useState<Record<ColumnKey, boolean>>(() => {
    try {
      const saved = localStorage.getItem('pm_visible_cols_v1');
      if (saved) return { ...DEFAULT_COLUMNS, ...JSON.parse(saved) };
    } catch {
      // ignore storage errors
    }
    return DEFAULT_COLUMNS;
  });
  const [colsOpen, setColsOpen] = useState(false);

  const toggleColumn = (key: ColumnKey) => {
    setColumns((prev) => {
      const next = { ...prev, [key]: !prev[key] };
      try {
        localStorage.setItem('pm_visible_cols_v1', JSON.stringify(next));
      } catch {
        // ignore
      }
      return next;
    });
  };

  // Check tier state & unified in-flight check lock across Ping cell, row Check, Inspector, and Bulk Check
  const [checkTier, setCheckTier] = useState<CheckTier>('tier1_intel');
  const [probeDomains, setProbeDomains] = useState('');
  const [checkingIds, setCheckingIds] = useState<Set<string>>(new Set());

  // Clear per-row checking spinner once SSE progress arrives for that proxy
  useEffect(() => {
    setCheckingIds((prev) => {
      if (prev.size === 0) return prev;
      let changed = false;
      const next = new Set(prev);
      for (const id of prev) {
        if (liveProgress[id]) {
          next.delete(id);
          changed = true;
        }
      }
      return changed ? next : prev;
    });
  }, [liveProgress]);

  const markChecking = (ids: string[]) => {
    if (ids.length === 0) return;
    setCheckingIds((prev) => {
      const next = new Set(prev);
      ids.forEach((id) => next.add(id));
      return next;
    });
    setTimeout(() => {
      setCheckingIds((prev) => {
        let changed = false;
        const next = new Set(prev);
        for (const id of ids) {
          if (next.delete(id)) changed = true;
        }
        return changed ? next : prev;
      });
    }, 25000);
  };

  const handleQuickPing = async (proxyId: string) => {
    if (checkingIds.has(proxyId)) return;
    markChecking([proxyId]);
    try {
      const res = await api.checkProxies([proxyId], 'tier0_liveness', []);
      if (!res.started && res.skipped_in_flight > 0) {
        onToast('Эта прокси уже проверяется');
      }
    } catch (e) {
      setCheckingIds((prev) => {
        const next = new Set(prev);
        next.delete(proxyId);
        return next;
      });
      onToast(`Ошибка пинга: ${(e as Error).message}`);
    }
  };

  // Bulk Import modal
  const [importOpen, setImportOpen] = useState(false);
  const [importRaw, setImportRaw] = useState('');
  const [importProto, setImportProto] = useState<ProxyProtocol>('http');
  const [importKind, setImportKind] = useState<ProxyKind>('static_dc');
  const [importTags, setImportTags] = useState('');
  const [importMaxSlots, setImportMaxSlots] = useState(4);
  const [importExpiry, setImportExpiry] = useState('');
  const [importAutoCheck, setImportAutoCheck] = useState(true);
  const [busy, setBusy] = useState(false);

  const deferredImportRaw = useDeferredValue(importRaw);
  const liveImportParsed = useMemo(
    () => parseBulkLinesLive(deferredImportRaw, importProto, proxies),
    [deferredImportRaw, importProto, proxies]
  );

  // Swap All modal & Reveal modal & Bulk Tag modal
  const [swapModal, setSwapModal] = useState<{ proxy: ProxyView; plan: SwapPreviewItem[] } | null>(
    null
  );
  const [revealModal, setRevealModal] = useState<RevealedProxySecret | null>(null);
  const [bulkTagOpen, setBulkTagOpen] = useState(false);
  const [bulkTagInput, setBulkTagInput] = useState('');

  // Keyboard shortcuts: `/` focuses search, `Esc` closes inspector / clears selection
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const inField =
        target &&
        (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.tagName === 'SELECT');
      if (e.key === '/' && !inField) {
        e.preventDefault();
        searchInputRef.current?.focus();
      } else if (e.key === 'Escape' && !inField) {
        if (colsOpen) setColsOpen(false);
        else if (inspectedId) setInspectedId(null);
        else if (selected.size > 0) setSelected(new Set());
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [colsOpen, inspectedId, selected.size]);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return proxies.filter((p) => {
      if (statusFilter === 'active' && p.status !== 'active') return false;
      if (statusFilter === 'degraded' && p.status !== 'degraded') return false;
      if (
        statusFilter === 'dead' &&
        p.status !== 'payment_required' &&
        p.status !== 'expired' &&
        p.status !== 'disabled'
      ) {
        return false;
      }
      if (statusFilter === 'banned' && !p.domain_health.some((d) => d.state === 'banned')) {
        return false;
      }
      if (activeTag && !p.tags.includes(activeTag)) return false;
      if (!q) return true;
      const hay = [
        p.label,
        p.host,
        String(p.port),
        p.protocol,
        p.intel?.exit_ip ?? '',
        p.intel?.country_code ?? '',
        p.intel?.asn_org ?? '',
        ...p.tags,
      ]
        .join(' ')
        .toLowerCase();
      return hay.includes(q);
    });
  }, [proxies, search, statusFilter, activeTag]);

  const inspectedProxy = useMemo(
    () => (inspectedId ? proxies.find((p) => p.id === inspectedId) ?? null : null),
    [proxies, inspectedId]
  );

  const inspectedSlots = useMemo(() => {
    if (!inspectedProxy) return [];
    return slots.filter(
      (s) =>
        s.primary_proxy_id === inspectedProxy.id ||
        s.domain_overrides.some((o) => o.proxy_id === inspectedProxy.id)
    );
  }, [inspectedProxy, slots]);

  const handleCheckboxClick = (idx: number, id: string, shiftKey: boolean) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (shiftKey && lastClickIndexRef.current !== null) {
        const [start, end] =
          idx > lastClickIndexRef.current
            ? [lastClickIndexRef.current, idx]
            : [idx, lastClickIndexRef.current];
        for (let i = start; i <= end; i++) {
          if (filtered[i]) next.add(filtered[i].id);
        }
      } else {
        if (next.has(id)) next.delete(id);
        else next.add(id);
      }
      return next;
    });
    lastClickIndexRef.current = idx;
  };

  const toggleAllVisible = () => {
    if (selected.size === filtered.length && filtered.length > 0) {
      setSelected(new Set());
    } else {
      setSelected(new Set(filtered.map((p) => p.id)));
    }
  };

  const runCheck = async (ids: string[]) => {
    const targetIds = ids.length > 0 ? ids : proxies.map((p) => p.id);
    const notBusy = targetIds.filter((id) => !checkingIds.has(id));
    if (notBusy.length === 0) {
      onToast('Проверка уже идёт');
      return;
    }
    markChecking(notBusy);
    try {
      const domains = probeDomains
        .split(/[,\s]+/)
        .map((s) => s.trim())
        .filter(Boolean);
      const res = await api.checkProxies(notBusy, checkTier, domains);
      if (res.total === 0) {
        onToast('Проверка уже идёт');
      } else if (res.skipped_in_flight > 0) {
        onToast(`Чек запущен (${res.total}, пропущено уже в работе: ${res.skipped_in_flight})`);
      } else {
        onToast(`Чек запущен (${res.total} прокси · ${tierShortLabel(checkTier)})`);
      }
    } catch (e) {
      onToast(`Ошибка: ${(e as Error).message}`);
    }
  };

  const handleBulkDelete = async () => {
    const ids = Array.from(selected);
    for (const id of ids) {
      await api.deleteProxy(id);
    }
    if (inspectedId && selected.has(inspectedId)) setInspectedId(null);
    setSelected(new Set());
    onToast(`Удалено прокси: ${ids.length}`);
    onRefresh();
  };

  const handleBulkAddTag = async () => {
    const newTags = bulkTagInput
      .split(/[,\s]+/)
      .map((s) => s.trim().toLowerCase())
      .filter(Boolean);
    if (newTags.length === 0) return;
    const ids = Array.from(selected);
    for (const id of ids) {
      const prx = proxies.find((p) => p.id === id);
      if (!prx) continue;
      const merged = Array.from(new Set([...prx.tags, ...newTags]));
      await api.patchProxy(id, { tags: merged });
    }
    setBulkTagOpen(false);
    setBulkTagInput('');
    onToast(`Теги добавлены к ${ids.length} прокси`);
    onRefresh();
  };

  const handleCommitImport = async () => {
    setBusy(true);
    try {
      const res = await api.importProxies({
        raw: importRaw,
        default_protocol: importProto,
        default_kind: importKind,
        default_tags: importTags
          .split(/[,\s]+/)
          .map((s) => s.trim())
          .filter(Boolean),
        max_slots: importMaxSlots,
        expires_at: importExpiry ? new Date(importExpiry).toISOString() : null,
        dry_run: false,
        auto_check: importAutoCheck,
      });
      const rep = res.report;
      onToast(
        `Импортировано: ${rep?.imported ?? 0}, обновлено: ${rep?.updated ?? 0}, дублей: ${
          (rep?.skipped_duplicates ?? 0) + res.duplicates_in_batch
        }`
      );
      setImportOpen(false);
      setImportRaw('');
      onRefresh();
    } catch (e) {
      onToast(`Ошибка импорта: ${(e as Error).message}`);
    } finally {
      setBusy(false);
    }
  };

  const openSwapAllPreview = async (proxy: ProxyView) => {
    try {
      const res = await api.swapAllOnProxy(proxy.id, true);
      setSwapModal({ proxy, plan: res.plan });
    } catch (e) {
      onToast(`Ошибка: ${(e as Error).message}`);
    }
  };

  const executeSwapAll = async () => {
    if (!swapModal) return;
    try {
      const res = await api.swapAllOnProxy(swapModal.proxy.id, false);
      onToast(
        `Hot-Swap выполнен: перенесено ${res.plan.length} слотов, закрыто туннелей: ${res.cancelled_tunnels}`
      );
      setSwapModal(null);
      onRefresh();
    } catch (e) {
      onToast(`Ошибка: ${(e as Error).message}`);
    }
  };

  const handleRotate = async (proxy: ProxyView) => {
    onToast(`Отправлен запрос смены IP для ${proxy.label}...`);
    try {
      const res = await api.rotateProxy(proxy.id);
      onToast(
        res.ip_changed
          ? `IP сменён: ${res.before_ip ?? '?'} → ${res.after_ip ?? '?'} (${res.poll_attempts} опросов)`
          : `Вебхук OK, но IP не изменился (${res.after_ip ?? '?'})`
      );
      onRefresh();
    } catch (e) {
      onToast(`Ошибка ротации: ${(e as Error).message}`);
    }
  };

  const handleReveal = async (proxy: ProxyView) => {
    try {
      const sec = await api.revealProxy(proxy.id);
      setRevealModal(sec);
    } catch (e) {
      onToast(`Ошибка: ${(e as Error).message}`);
    }
  };

  return (
    <>
      {/* Compact Command Header (Antigravity / Octo style) */}
      <header className="command-bar">
        <div className="command-left">
          <span className="page-title">Прокси</span>
          {activeTag && (
            <button type="button" className="pill pill-blue" onClick={onClearTag} title="Сбросить тег">
              #{activeTag} <X size={11} />
            </button>
          )}
          <div className="segmented" role="tablist" aria-label="Фильтр статуса">
            {(
              [
                ['all', `Все ${proxies.length}`],
                ['active', 'Актив'],
                ['degraded', 'Деград'],
                ['dead', '402'],
                ['banned', 'Баны'],
              ] as const
            ).map(([k, lbl]) => (
              <button
                key={k}
                type="button"
                role="tab"
                aria-selected={statusFilter === k}
                className={`seg-btn ${statusFilter === k ? 'active' : ''}`}
                onClick={() => setStatusFilter(k)}
              >
                {lbl}
              </button>
            ))}
          </div>
        </div>

        <div className="command-right">
          <div className="search-wrap">
            <Search size={13} />
            <input
              ref={searchInputRef}
              className="search-input"
              type="search"
              placeholder="Поиск IP, ASN, страны, тега..."
              value={search}
              onChange={(e) => setSearch(e.target.value)}
            />
            <span className="search-kbd">/</span>
          </div>

          <select
            className="select"
            style={{ height: 30, minWidth: 96 }}
            aria-label="Уровень проверки"
            value={checkTier}
            onChange={(e) => setCheckTier(e.target.value as CheckTier)}
          >
            <option value="tier0_liveness">T0 Liveness</option>
            <option value="tier1_intel">T1 Intel</option>
            <option value="tier2_fraud">T2 + Fraud</option>
            <option value="tier3_domains">T3 + Домены</option>
          </select>

          {checkTier === 'tier3_domains' && (
            <input
              className="input"
              style={{ height: 30, width: 170 }}
              placeholder="api.example.com, shop.example.org"
              value={probeDomains}
              onChange={(e) => setProbeDomains(e.target.value)}
            />
          )}

          <button
            type="button"
            className="btn"
            onClick={() => runCheck([])}
            disabled={proxies.length === 0 || (proxies.length > 0 && proxies.every((p) => checkingIds.has(p.id)))}
            title="Прочекать все прокси"
          >
            <RefreshCw size={13} className={checkingIds.size > 0 ? 'pm-spin' : undefined} /> Чек
          </button>

          {/* Octo-style column visibility toggle */}
          <div className="popover-wrap">
            <button
              type="button"
              className="btn"
              onClick={() => setColsOpen((v) => !v)}
              title="Настройка колонок"
              aria-expanded={colsOpen}
            >
              <Columns3 size={13} />
            </button>
            {colsOpen && (
              <div className="popover-menu">
                {(Object.keys(COLUMN_LABELS) as ColumnKey[]).map((key) => (
                  <label key={key} className="popover-check">
                    <input
                      type="checkbox"
                      checked={columns[key]}
                      onChange={() => toggleColumn(key)}
                    />
                    <span>{COLUMN_LABELS[key]}</span>
                  </label>
                ))}
              </div>
            )}
          </div>

          <button type="button" className="btn btn-primary" onClick={() => setImportOpen(true)}>
            <Plus size={14} /> Импорт
          </button>
        </div>
      </header>

      {/* Hairline SSE check progress bar */}
      {checkBanner && checkBanner.total > 0 && (
        <div className="thin-progress" title={`Чек: ${checkBanner.completed} / ${checkBanner.total}`}>
          <div
            className="thin-progress-fill"
            style={{ width: `${(checkBanner.completed / checkBanner.total) * 100}%` }}
          />
        </div>
      )}

      {/* Split Workspace: Full-bleed Data Table + Right Peek Inspector Drawer */}
      <div className="split-body">
        <div className="table-pane">
          <div tabIndex={0} role="region" aria-label="Таблица прокси" className="grid-scroll">
            {filtered.length === 0 ? (
              <div className="empty-state">
                <div style={{ fontWeight: 500, color: 'var(--text)' }}>
                  {proxies.length === 0 ? 'Список прокси пуст' : 'По текущему фильтру ничего не найдено'}
                </div>
                <div style={{ fontSize: 12.5, maxWidth: 420 }}>
                  Вставь прокси пачкой в любом формате (<code>socks5://user:pass@host:port</code>,{' '}
                  <code>host:port:user:pass</code>, <code>host:port@user:pass</code>) — парсер
                  автоматически распознает протокол, теги и ссылки ротации.
                </div>
                {proxies.length === 0 && (
                  <button
                    type="button"
                    className="btn btn-primary"
                    style={{ marginTop: 4 }}
                    onClick={() => setImportOpen(true)}
                  >
                    <Plus size={14} /> Импортировать прокси
                  </button>
                )}
              </div>
            ) : (
              <table className="data-grid">
                <thead>
                  <tr>
                    <th style={{ width: 34 }}>
                      <input
                        type="checkbox"
                        aria-label="Выбрать все"
                        checked={filtered.length > 0 && selected.size === filtered.length}
                        onChange={toggleAllVisible}
                      />
                    </th>
                    <th>Прокси</th>
                    {columns.geo && <th>Exit IP / Гео</th>}
                    {columns.latency && <th>Пинг</th>}
                    {columns.purity && <th>Чистота</th>}
                    {columns.slots && <th>Слоты</th>}
                    {columns.tags && <th>Теги</th>}
                    {columns.domains && <th>Домены</th>}
                    {columns.expires && <th>Срок</th>}
                    <th style={{ width: 88, textAlign: 'right' }}></th>
                  </tr>
                </thead>
                <tbody>
                  {filtered.map((p, idx) => {
                    const live = liveProgress[p.id];
                    const effStatus = live?.status ?? p.status;
                    const exitIp = live?.exit_ip ?? p.intel?.exit_ip;
                    const cc = live?.country_code ?? p.intel?.country_code;
                    const ping =
                      live?.connect_ms ?? live?.ping_ms ?? p.intel?.connect_ms ?? p.intel?.ping_ms;
                    const fraud = live?.fraud_score ?? p.intel?.fraud_score;
                    const isSelected = selected.has(p.id);
                    const isInspected = inspectedId === p.id;
                    const badDomains = p.domain_health.filter((d) => d.state !== 'healthy');

                    return (
                      <tr
                        key={p.id}
                        className={
                          isInspected ? 'row-inspected' : isSelected ? 'row-selected' : undefined
                        }
                        onClick={() => setInspectedId(isInspected ? null : p.id)}
                      >
                        <td
                          onClick={(e) => {
                            e.stopPropagation();
                            handleCheckboxClick(idx, p.id, e.shiftKey);
                          }}
                        >
                          <input
                            type="checkbox"
                            aria-label={`Выбрать ${p.label}`}
                            checked={isSelected}
                            onChange={() => {}}
                          />
                        </td>
                        <td>
                          <div className="row-flex" style={{ flexWrap: 'nowrap', gap: 8 }}>
                            <StatusDot status={effStatus} />
                            <div style={{ minWidth: 0 }}>
                              <div style={{ fontWeight: 500, display: 'flex', alignItems: 'center', gap: 6 }}>
                                <span>{p.label}</span>
                                <span className="pill" style={{ fontSize: 10 }}>
                                  {p.protocol}
                                </span>
                                {p.has_rotation_url && (
                                  <span className="pill pill-blue" style={{ fontSize: 10 }}>
                                    mobile
                                  </span>
                                )}
                              </div>
                              <div className="mono muted" style={{ fontSize: 11 }}>
                                {p.host}:{p.port}
                              </div>
                            </div>
                          </div>
                        </td>
                        {columns.geo && (
                          <td>
                            <div className="mono" style={{ fontSize: 12 }}>
                              {cc && <span className="sec">{cc} · </span>}
                              {exitIp ?? <span className="muted">—</span>}
                            </div>
                            {p.intel?.asn_org && (
                              <div
                                className="muted"
                                style={{
                                  fontSize: 11,
                                  maxWidth: 190,
                                  overflow: 'hidden',
                                  textOverflow: 'ellipsis',
                                }}
                                title={p.intel.asn_org}
                              >
                                {p.intel.asn ? `AS${p.intel.asn} ` : ''}
                                {p.intel.asn_org}
                              </div>
                            )}
                          </td>
                        )}
                        {columns.latency && (
                          <td
                            className="mono"
                            onClick={(e) => {
                              e.stopPropagation();
                            }}
                          >
                            <button
                              type="button"
                              className="ping-btn mono"
                              title="Клик — проверить пинг (Tier 0)"
                              disabled={checkingIds.has(p.id)}
                              onClick={() => handleQuickPing(p.id)}
                            >
                              {checkingIds.has(p.id) ? (
                                <RefreshCw size={12} className="pm-spin muted" />
                              ) : ping != null ? (
                                <span
                                  style={{
                                    color:
                                      ping < 120
                                        ? 'var(--green)'
                                        : ping < 350
                                        ? 'var(--text)'
                                        : 'var(--amber)',
                                  }}
                                >
                                  {ping} ms
                                </span>
                              ) : (
                                <span className="muted">—</span>
                              )}
                            </button>
                          </td>
                        )}
                        {columns.purity && (
                          <td>
                            {fraud != null ? (
                              <span
                                className={`pill mono ${
                                  fraud <= 20
                                    ? 'pill-green'
                                    : fraud <= 50
                                    ? 'pill-amber'
                                    : 'pill-red'
                                }`}
                              >
                                {fraud}
                                {p.intel && p.intel.blocklist_hits.length > 0
                                  ? ` · ${p.intel.blocklist_hits.length}`
                                  : ''}
                              </span>
                            ) : (
                              <span className="muted">—</span>
                            )}
                          </td>
                        )}
                        {columns.slots && (
                          <td className="mono">
                            <span
                              className={
                                p.active_slots_count >= p.max_slots ? 'pill pill-amber' : 'sec'
                              }
                            >
                              {p.active_slots_count}/{p.max_slots}
                            </span>
                          </td>
                        )}
                        {columns.tags && (
                          <td>
                            <div className="row-flex" style={{ gap: 4 }}>
                              {p.tags.slice(0, 3).map((t) => (
                                <span key={t} className="pill">
                                  #{t}
                                </span>
                              ))}
                              {p.tags.length > 3 && (
                                <span className="muted" style={{ fontSize: 11 }}>
                                  +{p.tags.length - 3}
                                </span>
                              )}
                            </div>
                          </td>
                        )}
                        {columns.domains && (
                          <td>
                            {badDomains.length === 0 ? (
                              <span className="muted" style={{ fontSize: 11.5 }}>
                                {p.domain_health.length > 0 ? `${p.domain_health.length} ok` : '—'}
                              </span>
                            ) : (
                              <div className="row-flex" style={{ gap: 4 }}>
                                {badDomains.slice(0, 2).map((d) => (
                                  <span
                                    key={d.domain_key}
                                    className={`pill ${
                                      d.state === 'banned' ? 'pill-red' : 'pill-amber'
                                    }`}
                                  >
                                    {d.domain_key}
                                  </span>
                                ))}
                              </div>
                            )}
                          </td>
                        )}
                        {columns.expires && (
                          <td className="mono sec" style={{ fontSize: 11.5 }}>
                            {formatExpiry(p.expires_at)}
                          </td>
                        )}
                        <td
                          style={{ textAlign: 'right' }}
                          onClick={(e) => {
                            e.stopPropagation();
                          }}
                        >
                          <div className="row-actions">
                            <button
                              type="button"
                              className="btn-icon"
                              title={checkingIds.has(p.id) ? 'Проверяется...' : 'Проверить'}
                              disabled={checkingIds.has(p.id)}
                              onClick={() => runCheck([p.id])}
                            >
                              <RefreshCw size={13} className={checkingIds.has(p.id) ? 'pm-spin' : undefined} />
                            </button>
                            <button
                              type="button"
                              className="btn-icon"
                              title="1-Click Hot-Swap слотов"
                              onClick={() => openSwapAllPreview(p)}
                            >
                              <ArrowLeftRight size={13} />
                            </button>
                            {p.has_rotation_url && (
                              <button
                                type="button"
                                className="btn-icon"
                                title="Сменить IP"
                                onClick={() => handleRotate(p)}
                              >
                                <RotateCw size={13} />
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
          </div>

          {/* Dolphin Anty / Linear Floating Bulk Action Dock — scoped strictly to table-pane */}
          {selected.size > 0 && (
            <div className="bulk-dock" role="toolbar" aria-label="Массовые действия">
              <span className="bulk-count mono">Выбрано: {selected.size}</span>
              <button
                type="button"
                className="btn btn-xs"
                onClick={() => runCheck(Array.from(selected))}
              >
                <RefreshCw size={12} /> Чек ({tierShortLabel(checkTier)})
              </button>
              <button
                type="button"
                className="btn btn-xs"
                onClick={() => setBulkTagOpen(true)}
              >
                <Tag size={12} /> Теги
              </button>
              <button type="button" className="btn btn-xs btn-danger" onClick={handleBulkDelete}>
                <Trash2 size={12} /> Удалить
              </button>
              <button
                type="button"
                className="btn-icon"
                title="Снять выделение (Esc)"
                onClick={() => setSelected(new Set())}
              >
                <X size={13} />
              </button>
            </div>
          )}
        </div>

        {/* Right Peek Inspector Drawer (ShardBrowser / Octo style) */}
        {inspectedProxy && (
          <ProxyInspectorDrawer
            proxy={inspectedProxy}
            boundSlots={inspectedSlots}
            isChecking={checkingIds.has(inspectedProxy.id)}
            onClose={() => setInspectedId(null)}
            onCheck={() => runCheck([inspectedProxy.id])}
            onSwapAll={() => openSwapAllPreview(inspectedProxy)}
            onRotate={() => handleRotate(inspectedProxy)}
            onReveal={() => handleReveal(inspectedProxy)}
            onRefresh={onRefresh}
            onToast={onToast}
          />
        )}
      </div>

      {/* Bulk Import Modal — Live IDE Syntax Highlighting & Instant Validation */}
      <ModalDialog
        open={importOpen}
        title="Импорт прокси пачкой"
        onClose={() => setImportOpen(false)}
        footer={
          <>
            <button type="button" className="btn" onClick={() => setImportOpen(false)}>
              Отмена
            </button>
            <button
              type="button"
              className="btn btn-primary"
              onClick={handleCommitImport}
              disabled={busy || liveImportParsed.validCount === 0}
            >
              {liveImportParsed.validCount > 0
                ? `Импортировать ${liveImportParsed.validCount}`
                : 'Импортировать'}
            </button>
          </>
        }
      >
        <ProxyBulkEditor
          value={importRaw}
          onChange={setImportRaw}
          defaultProtocol={importProto}
          parsed={liveImportParsed}
        />
        <div className="form-grid">
          <div className="field">
            <label>Протокол по умолчанию</label>
            <select
              className="select"
              value={importProto}
              onChange={(e) => setImportProto(e.target.value as ProxyProtocol)}
            >
              <option value="http">HTTP</option>
              <option value="socks5">SOCKS5</option>
              <option value="https">HTTPS</option>
            </select>
          </div>
          <div className="field">
            <label>Тип прокси</label>
            <select
              className="select"
              value={importKind}
              onChange={(e) => setImportKind(e.target.value as ProxyKind)}
            >
              <option value="static_dc">Static DC (IPv4)</option>
              <option value="static_isp">Static ISP (IPv4)</option>
              <option value="residential">Residential</option>
              <option value="mobile">Mobile</option>
            </select>
          </div>
          <div className="field">
            <label>Теги</label>
            <input
              className="input"
              placeholder="fast-eu, pool-a"
              value={importTags}
              onChange={(e) => setImportTags(e.target.value)}
            />
          </div>
          <div className="field">
            <label>Лимит слотов (1..N)</label>
            <input
              className="input"
              type="number"
              min={1}
              max={100}
              value={importMaxSlots}
              onChange={(e) => setImportMaxSlots(Number(e.target.value) || 1)}
            />
          </div>
          <div className="field">
            <label>Истекает</label>
            <input
              className="input"
              type="datetime-local"
              value={importExpiry}
              onChange={(e) => setImportExpiry(e.target.value)}
            />
          </div>
        </div>
        <label style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 12.5 }}>
          <input
            type="checkbox"
            checked={importAutoCheck}
            onChange={(e) => setImportAutoCheck(e.target.checked)}
          />
          Сразу прочекать после импорта (Tier 1: Exit IP + Geo/ASN + Purity)
        </label>
      </ModalDialog>

      {/* Bulk Add Tags Modal */}
      <ModalDialog
        open={bulkTagOpen}
        title={`Добавить теги к ${selected.size} прокси`}
        onClose={() => setBulkTagOpen(false)}
        footer={
          <>
            <button type="button" className="btn" onClick={() => setBulkTagOpen(false)}>
              Отмена
            </button>
            <button type="button" className="btn btn-primary" onClick={handleBulkAddTag}>
              Применить
            </button>
          </>
        }
      >
        <div className="field">
          <label>Теги через запятую или пробел</label>
          <input
            className="input"
            autoFocus
            placeholder="fast-eu, pool-safe"
            value={bulkTagInput}
            onChange={(e) => setBulkTagInput(e.target.value)}
          />
        </div>
      </ModalDialog>

      {/* 1-Click Hot-Swap Preview Modal */}
      <ModalDialog
        open={Boolean(swapModal)}
        title={`Hot-Swap всех слотов с ${swapModal?.proxy.label ?? ''}`}
        onClose={() => setSwapModal(null)}
        footer={
          <>
            <button type="button" className="btn" onClick={() => setSwapModal(null)}>
              Отмена
            </button>
            <button
              type="button"
              className="btn btn-primary"
              disabled={!swapModal || swapModal.plan.length === 0}
              onClick={executeSwapAll}
            >
              Выполнить Hot-Swap
            </button>
          </>
        }
      >
        {swapModal && swapModal.plan.length === 0 ? (
          <p className="sec" style={{ margin: 0 }}>
            На этом прокси сейчас нет активных слотов.
          </p>
        ) : (
          <div className="surface-card">
            <table className="data-grid">
              <thead>
                <tr>
                  <th>Проект</th>
                  <th>Слот</th>
                  <th>Назначение</th>
                </tr>
              </thead>
              <tbody>
                {swapModal?.plan.map((item) => (
                  <tr key={item.slot_id}>
                    <td className="mono">{item.project_slug}</td>
                    <td>
                      <strong>{item.label}</strong>{' '}
                      <span className="muted mono">({item.external_identity_id})</span>
                    </td>
                    <td>
                      {item.new_proxy_id ? (
                        <span className="pill pill-green">
                          → {item.new_proxy_label ?? item.new_proxy_id}
                        </span>
                      ) : (
                        <span className="pill pill-red">{item.error}</span>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </ModalDialog>

      {/* Audited Reveal Secret Modal */}
      <ModalDialog
        open={Boolean(revealModal)}
        title="Секрет прокси (зафиксировано в аудите)"
        onClose={() => setRevealModal(null)}
        footer={
          <button type="button" className="btn btn-primary" onClick={() => setRevealModal(null)}>
            Закрыть
          </button>
        }
      >
        {revealModal && (
          <>
            <div className="pill pill-amber" style={{ alignSelf: 'flex-start' }}>
              <ShieldAlert size={12} /> Ботам отдавай Slot URL, а не сырой пароль прокси
            </div>
            <pre className="code-block">{revealModal.formatted_url}</pre>
            {revealModal.rotation_url && (
              <div className="field">
                <label>Rotation URL</label>
                <pre className="code-block">{revealModal.rotation_url}</pre>
              </div>
            )}
            <button
              type="button"
              className="btn"
              style={{ alignSelf: 'flex-start' }}
              onClick={() => {
                navigator.clipboard.writeText(revealModal.formatted_url);
                onToast('Скопировано');
              }}
            >
              <Copy size={13} /> Скопировать URL
            </button>
          </>
        )}
      </ModalDialog>
    </>
  );
}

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

function ProxyInspectorDrawer({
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
  const [label, setLabel] = useState(proxy.label);
  const [tags, setTags] = useState(proxy.tags.join(', '));
  const [maxSlots, setMaxSlots] = useState(proxy.max_slots);
  const [status, setStatus] = useState<ProxyStatus>(proxy.status);
  const [expires, setExpires] = useState(proxy.expires_at ? proxy.expires_at.slice(0, 16) : '');
  const [rotUrl, setRotUrl] = useState('');
  const [banDomain, setBanDomain] = useState('');
  const [banTtl, setBanTtl] = useState('30');

  useEffect(() => {
    setLabel(proxy.label);
    setTags(proxy.tags.join(', '));
    setMaxSlots(proxy.max_slots);
    setStatus(proxy.status);
    setExpires(proxy.expires_at ? proxy.expires_at.slice(0, 16) : '');
    setRotUrl('');
  }, [proxy]);

  const saveEdit = async () => {
    try {
      const patch: Record<string, unknown> = {
        label,
        max_slots: maxSlots,
        status,
        tags: tags
          .split(/[,\s]+/)
          .map((t) => t.trim())
          .filter(Boolean),
        expires_at: expires ? new Date(expires).toISOString() : null,
      };
      if (rotUrl.trim()) patch.rotation_url = rotUrl.trim();
      await api.patchProxy(proxy.id, patch);
      onToast('Сохранено');
      onRefresh();
    } catch (e) {
      onToast(`Ошибка: ${(e as Error).message}`);
    }
  };

  const handleBan = async () => {
    if (!banDomain.trim()) return;
    try {
      const ttl = parseInt(banTtl, 10);
      await api.banDomain(
        proxy.id,
        banDomain.trim(),
        Number.isFinite(ttl) && ttl > 0 ? ttl : undefined
      );
      onToast(`Забанен ${banDomain.trim()} на ${proxy.label}`);
      setBanDomain('');
      onRefresh();
    } catch (e) {
      onToast(`Ошибка: ${(e as Error).message}`);
    }
  };

  return (
    <aside className="inspector" aria-label="Инспектор прокси">
      <div className="inspector-header">
        <div style={{ minWidth: 0 }}>
          <div className="row-flex" style={{ gap: 7 }}>
            <StatusDot status={proxy.status} />
            <strong style={{ fontSize: 13.5, overflow: 'hidden', textOverflow: 'ellipsis' }}>
              {proxy.label}
            </strong>
          </div>
          <div className="mono muted" style={{ fontSize: 11.5, marginTop: 2 }}>
            {proxy.protocol}://{proxy.host}:{proxy.port} · {proxy.kind}
          </div>
        </div>
        <button type="button" className="btn-icon" onClick={onClose} title="Закрыть (Esc)">
          <X size={15} />
        </button>
      </div>

      <div className="inspector-body">
        {/* Quick Actions */}
        <div className="row-flex">
          <button type="button" className="btn btn-xs" disabled={isChecking} onClick={onCheck}>
            <RefreshCw size={12} className={isChecking ? 'pm-spin' : undefined} />{' '}
            {isChecking ? 'Чек...' : 'Чек'}
          </button>
          <button type="button" className="btn btn-xs" onClick={onSwapAll}>
            <ArrowLeftRight size={12} /> Hot-Swap
          </button>
          {proxy.has_rotation_url && (
            <button type="button" className="btn btn-xs" onClick={onRotate}>
              <RotateCw size={12} /> Rotate IP
            </button>
          )}
          <button type="button" className="btn btn-xs" onClick={onReveal}>
            <Eye size={12} /> Секрет
          </button>
        </div>

        {/* Network Intel */}
        <div className="insp-section">
          <div className="insp-title">Сеть и чистота IP</div>
          <div className="kv-grid">
            <div className="kv-item">
              <span className="kv-label">Exit IP</span>
              <span className="kv-val mono">{proxy.intel?.exit_ip ?? '—'}</span>
            </div>
            <div className="kv-item">
              <span className="kv-label">Гео</span>
              <span className="kv-val">
                {proxy.intel?.country_code
                  ? `${proxy.intel.country_code}${proxy.intel.city ? `, ${proxy.intel.city}` : ''}`
                  : '—'}
              </span>
            </div>
            <div className="kv-item">
              <span className="kv-label">ASN / Тип</span>
              <span className="kv-val" title={proxy.intel?.asn_org ?? ''}>
                {proxy.intel?.asn ? `AS${proxy.intel.asn}` : '—'}
                {proxy.intel?.ip_type ? ` · ${proxy.intel.ip_type}` : ''}
              </span>
            </div>
            <div className="kv-item">
              <span className="kv-label">Connect / Ping</span>
              <span className="kv-val mono">
                {proxy.intel?.connect_ms ?? '—'} / {proxy.intel?.ping_ms ?? '—'} ms
              </span>
            </div>
            <div className="kv-item">
              <span className="kv-label">Fraud Score</span>
              <span className="kv-val mono">
                {proxy.intel?.fraud_score != null ? `${proxy.intel.fraud_score} / 100` : '—'}
              </span>
            </div>
            <div className="kv-item">
              <span className="kv-label">Трафик (In / Out)</span>
              <span className="kv-val mono">
                {fmtBytes(proxy.bytes_in)} / {fmtBytes(proxy.bytes_out)}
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

        {/* Bound Slots across projects */}
        <div className="insp-section">
          <div className="insp-title">
            <span>Слоты на этом прокси</span>
            <span className="mono">
              {boundSlots.length}/{proxy.max_slots}
            </span>
          </div>
          {boundSlots.length === 0 ? (
            <div className="muted" style={{ fontSize: 12 }}>
              Свободен — слоты не привязаны.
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
                      {s.project_slug} · {s.external_identity_id}
                    </div>
                  </div>
                  <button
                    type="button"
                    className="btn btn-xs"
                    onClick={() => {
                      navigator.clipboard.writeText(s.http_proxy_url);
                      onToast('Скопирован HTTP Slot URL');
                    }}
                  >
                    <Copy size={11} /> URL
                  </button>
                </div>
              ))}
            </div>
          )}
        </div>

        {/* Per-Domain Health & Quick Ban */}
        <div className="insp-section">
          <div className="insp-title">Пер-доменное здоровье</div>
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
                    <div className="mono muted" style={{ fontSize: 10.5 }}>
                      403:{d.l7_403_1h} · 429:{d.l7_429_1h} · 200:{d.l7_200_1h}
                    </div>
                  </div>
                  {d.state === 'banned' ? (
                    <button
                      type="button"
                      className="btn btn-xs"
                      onClick={async () => {
                        await api.unbanDomain(proxy.id, d.domain_key);
                        onToast(`Разбанен ${d.domain_key}`);
                        onRefresh();
                      }}
                    >
                      Разбанить
                    </button>
                  ) : (
                    <span className={`pill ${d.state === 'healthy' ? 'pill-green' : 'pill-amber'}`}>
                      {d.state}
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
              placeholder="Забанить домен (api.example.com)"
              value={banDomain}
              onChange={(e) => setBanDomain(e.target.value)}
            />
            <input
              className="input mono"
              style={{ width: 54 }}
              title="TTL (минут)"
              value={banTtl}
              onChange={(e) => setBanTtl(e.target.value)}
            />
            <button type="button" className="btn btn-xs btn-danger" onClick={handleBan}>
              <Ban size={12} />
            </button>
          </div>
        </div>

        {/* Inline Settings Edit */}
        <div className="insp-section">
          <div className="insp-title">Параметры</div>
          <div className="field">
            <label>Название</label>
            <input className="input" value={label} onChange={(e) => setLabel(e.target.value)} />
          </div>
          <div className="form-grid" style={{ gridTemplateColumns: '1fr 90px' }}>
            <div className="field">
              <label>Статус</label>
              <select
                className="select"
                value={status}
                onChange={(e) => setStatus(e.target.value as ProxyStatus)}
              >
                <option value="active">active</option>
                <option value="degraded">degraded</option>
                <option value="draining">draining</option>
                <option value="disabled">disabled</option>
                <option value="payment_required">payment_required</option>
                <option value="expired">expired</option>
              </select>
            </div>
            <div className="field">
              <label>Макс. слотов</label>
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
            <label>Теги (через запятую)</label>
            <input className="input" value={tags} onChange={(e) => setTags(e.target.value)} />
          </div>
          <div className="field">
            <label>Истекает</label>
            <input
              className="input"
              type="datetime-local"
              value={expires}
              onChange={(e) => setExpires(e.target.value)}
            />
          </div>
          <div className="field">
            <label>Ссылка смены IP (если мобильный)</label>
            <input
              className="input"
              placeholder={proxy.has_rotation_url ? '•••••••• (задана)' : 'https://...'}
              value={rotUrl}
              onChange={(e) => setRotUrl(e.target.value)}
            />
          </div>
          <div className="row-flex" style={{ justifyContent: 'space-between', marginTop: 4 }}>
            <button
              type="button"
              className="btn btn-xs btn-danger"
              onClick={async () => {
                await api.deleteProxy(proxy.id);
                onToast(`Удалён ${proxy.label}`);
                onClose();
                onRefresh();
              }}
            >
              <Trash2 size={12} /> Удалить
            </button>
            <button type="button" className="btn btn-xs btn-primary" onClick={saveEdit}>
              Сохранить
            </button>
          </div>
        </div>
      </div>
    </aside>
  );
}

function tierShortLabel(t: CheckTier): string {
  switch (t) {
    case 'tier0_liveness':
      return 'T0';
    case 'tier1_intel':
      return 'T1';
    case 'tier2_fraud':
      return 'T2';
    case 'tier3_domains':
      return 'T3';
  }
}

function StatusDot({ status }: { status: ProxyStatus }) {
  const cls =
    status === 'active'
      ? 'dot-green'
      : status === 'degraded' || status === 'draining'
      ? 'dot-amber'
      : status === 'payment_required' || status === 'expired'
      ? 'dot-red'
      : 'dot-muted';
  return <span className={`dot ${cls}`} title={status} />;
}

function formatExpiry(iso: string | null): string {
  if (!iso) return '—';
  const diffMs = new Date(iso).getTime() - Date.now();
  const hrs = Math.round(diffMs / 3600_000);
  if (hrs < 0) return 'истёк';
  if (hrs < 48) return `${hrs}ч`;
  return `${Math.round(hrs / 24)}д`;
}

function fmtBytes(b: number): string {
  if (b < 1024) return `${b}B`;
  if (b < 1024 * 1024) return `${(b / 1024).toFixed(0)}K`;
  if (b < 1024 * 1024 * 1024) return `${(b / (1024 * 1024)).toFixed(1)}M`;
  return `${(b / (1024 * 1024 * 1024)).toFixed(2)}G`;
}
