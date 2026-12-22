import { Fragment, useDeferredValue, useEffect, useMemo, useRef, useState } from 'react';
import {
  ArrowDown,
  ArrowLeftRight,
  ArrowUp,
  Ban,
  Check,
  ChevronDown,
  ChevronRight,
  ChevronUp,
  Columns3,
  Copy,
  Download,
  ExternalLink,
  Eye,
  Plus,
  RefreshCw,
  RotateCw,
  Search,
  ShieldAlert,
  SlidersHorizontal,
  Tag,
  Trash2,
  X,
} from 'lucide-react';
import { api } from '../api';
import type { Locale, TranslateFn } from '../i18n';
import { localizeApiError, localizeSwapError } from '../i18n/backend';
import { useI18n } from '../i18n/context';
import {
  formatBytes,
  formatCountryName,
  formatDate,
  formatDateTime,
  formatExpiry,
  formatTime,
} from '../i18n/format';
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
import { CountryFlag } from './CountryFlag';
import { ModalDialog } from './ModalDialog';
import { ProxyBulkEditor } from './ProxyBulkEditor';
import { SHARDX_REF_URL, ShardXIcon } from './ShardXIcon';

interface Props {
  proxies: ProxyView[];
  slots: SlotView[];
  feedsLoaded: boolean;
  activeTag: string | null;
  onClearTag: () => void;
  liveProgress: Record<string, CheckProgressEvent>;
  checkBanner: { completed: number; total: number } | null;
  onRefresh: () => void;
  onToast: (msg: string) => void;
}

type ColumnKey = 'geo' | 'latency' | 'purity' | 'slots' | 'tags' | 'domains' | 'expires';
type SortKey = 'proxy' | 'geo' | 'latency' | 'purity' | 'slots' | 'expires';
type SortDir = 'asc' | 'desc';
type GroupByKey = 'none' | 'country' | 'asn' | 'status' | 'tag';

const DEFAULT_COLUMNS: Record<ColumnKey, boolean> = {
  geo: true,
  latency: true,
  purity: true,
  slots: true,
  tags: true,
  domains: true,
  expires: false,
};

const COLUMN_KEYS: ColumnKey[] = ['geo', 'latency', 'purity', 'slots', 'tags', 'domains', 'expires'];

function columnLabel(key: ColumnKey, t: TranslateFn): string {
  switch (key) {
    case 'geo':
      return t('proxies.col.geo');
    case 'latency':
      return t('proxies.col.latency');
    case 'purity':
      return t('proxies.col.purity');
    case 'slots':
      return t('proxies.col.slotsFull');
    case 'tags':
      return t('proxies.col.tags');
    case 'domains':
      return t('proxies.col.domains');
    case 'expires':
      return t('proxies.col.expires');
  }
}

export function ProxiesView({
  proxies,
  slots,
  feedsLoaded,
  activeTag,
  onClearTag,
  liveProgress,
  checkBanner,
  onRefresh,
  onToast,
}: Props) {
  const { locale, t, tp } = useI18n();
  const [search, setSearch] = useState('');
  const [statusFilter, setStatusFilter] = useState<'all' | 'active' | 'degraded' | 'dead' | 'banned'>(
    'all'
  );
  const [countryFilter, setCountryFilter] = useState<string | null>(null);
  const [asnFilter, setAsnFilter] = useState<string | null>(null);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [inspectedId, setInspectedId] = useState<string | null>(null);
  const lastClickIndexRef = useRef<number | null>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);

  // Persisted sorting
  const [sortState, setSortState] = useState<{ key: SortKey; dir: SortDir } | null>(() => {
    try {
      const saved = localStorage.getItem('pm_sort_v1');
      if (saved) return JSON.parse(saved);
    } catch {
      // ignore
    }
    return null;
  });

  const toggleSort = (key: SortKey) => {
    setSortState((prev) => {
      let next: { key: SortKey; dir: SortDir } | null;
      if (!prev || prev.key !== key) next = { key, dir: 'asc' };
      else if (prev.dir === 'asc') next = { key, dir: 'desc' };
      else next = null;
      try {
        if (next) localStorage.setItem('pm_sort_v1', JSON.stringify(next));
        else localStorage.removeItem('pm_sort_v1');
      } catch {
        // ignore
      }
      return next;
    });
  };

  // Persisted grouping
  const [groupBy, setGroupBy] = useState<GroupByKey>(() => {
    try {
      const saved = localStorage.getItem('pm_groupby_v1') as GroupByKey | null;
      if (saved && ['none', 'country', 'asn', 'status', 'tag'].includes(saved)) return saved;
    } catch {
      // ignore
    }
    return 'none';
  });
  const [collapsedGroups, setCollapsedGroups] = useState<Set<string>>(new Set());

  const changeGroupBy = (g: GroupByKey) => {
    setGroupBy(g);
    setCollapsedGroups(new Set());
    try {
      localStorage.setItem('pm_groupby_v1', g);
    } catch {
      // ignore
    }
  };

  // Persisted column visibility (v2: expires hidden by default — auto-synced via provider API)
  const [columns, setColumns] = useState<Record<ColumnKey, boolean>>(() => {
    try {
      const saved = localStorage.getItem('pm_visible_cols_v2');
      if (saved) return { ...DEFAULT_COLUMNS, ...JSON.parse(saved) };
    } catch {
      // ignore
    }
    return DEFAULT_COLUMNS;
  });
  const [colsMenu, setColsMenu] = useState<{ x: number; y: number } | null>(null);
  const [viewMenuOpen, setViewMenuOpen] = useState(false);
  const [viewSubmenu, setViewSubmenu] = useState<'group' | 'sort' | 'cols' | null>(null);
  const [dockCheckOpen, setDockCheckOpen] = useState(false);

  const toggleColumn = (key: ColumnKey) => {
    setColumns((prev) => {
      const next = { ...prev, [key]: !prev[key] };
      try {
        localStorage.setItem('pm_visible_cols_v2', JSON.stringify(next));
      } catch {
        // ignore
      }
      return next;
    });
  };

  // Inline quick-add tag state
  const [inlineTagProxyId, setInlineTagProxyId] = useState<string | null>(null);
  const [inlineTagVal, setInlineTagVal] = useState('');

  // Right-click context menu state
  const [ctxMenu, setCtxMenu] = useState<{ x: number; y: number; proxy: ProxyView } | null>(null);

  // Check tier state & unified in-flight check lock
  const [checkTier, setCheckTier] = useState<CheckTier>('tier1_intel');
  const [probeDomains, setProbeDomains] = useState('');
  const [checkingIds, setCheckingIds] = useState<Set<string>>(new Set());
  const [refreshingFeeds, setRefreshingFeeds] = useState(false);

  // Bulk Import modal
  const [importOpen, setImportOpen] = useState(false);
  const [importRaw, setImportRaw] = useState('');
  const [importProto, setImportProto] = useState<ProxyProtocol>('http');
  const [importKind, setImportKind] = useState<ProxyKind>('static_dc');
  const [importTags, setImportTags] = useState('');
  const [importMaxSlots, setImportMaxSlots] = useState(4);
  const [importAutoCheck, setImportAutoCheck] = useState(true);
  const [busy, setBusy] = useState(false);

  const deferredImportRaw = useDeferredValue(importRaw);
  const liveImportParsed = useMemo(
    () => parseBulkLinesLive(deferredImportRaw, importProto, proxies),
    [deferredImportRaw, importProto, proxies]
  );

  // Modals: Swap All, Reveal, Bulk Tag, Bulk Meta (Expiry/Limit)
  const [swapModal, setSwapModal] = useState<{ proxy: ProxyView; plan: SwapPreviewItem[] } | null>(
    null
  );
  const [revealModal, setRevealModal] = useState<RevealedProxySecret | null>(null);
  const [bulkTagOpen, setBulkTagOpen] = useState(false);
  const [bulkTagInput, setBulkTagInput] = useState('');
  const [bulkMetaOpen, setBulkMetaOpen] = useState(false);
  const [bulkMetaSlots, setBulkMetaSlots] = useState('');
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [confirmDeleteIds, setConfirmDeleteIds] = useState<string[]>([]);

  // Drag-to-select state (click & drag down/up across checkbox column)
  const dragSelectRef = useRef<{
    mode: 'select' | 'deselect';
    startIdx: number;
    baseSelected: Set<string>;
  } | null>(null);
  const [isDragSelecting, setIsDragSelecting] = useState(false);

  useEffect(() => {
    const endDrag = () => {
      if (dragSelectRef.current) {
        dragSelectRef.current = null;
        setIsDragSelecting(false);
      }
    };
    window.addEventListener('mouseup', endDrag);
    window.addEventListener('blur', endDrag);
    return () => {
      window.removeEventListener('mouseup', endDrag);
      window.removeEventListener('blur', endDrag);
    };
  }, []);

  // Clear per-row checking spinner once SSE progress arrives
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

  // Close popovers/context menus on any outside click
  useEffect(() => {
    if (!ctxMenu && !colsMenu && !viewMenuOpen && !dockCheckOpen) return;
    const close = () => {
      setCtxMenu(null);
      setColsMenu(null);
      setViewMenuOpen(false);
      setViewSubmenu(null);
      setDockCheckOpen(false);
    };
    window.addEventListener('click', close);
    return () => {
      window.removeEventListener('click', close);
    };
  }, [ctxMenu, colsMenu, viewMenuOpen, dockCheckOpen]);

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

  const runCheckWithTier = async (ids: string[], tier: CheckTier) => {
    const targetIds = ids.length > 0 ? ids : proxies.map((p) => p.id);
    const notBusy = targetIds.filter((id) => !checkingIds.has(id));
    if (notBusy.length === 0) {
      onToast(t('proxies.toastCheckInProgress'));
      return;
    }
    markChecking(notBusy);
    try {
      const domains =
        tier === 'tier3_domains'
          ? probeDomains
              .split(/[,\s]+/)
              .map((s) => s.trim())
              .filter(Boolean)
          : [];
      const res = await api.checkProxies(notBusy, tier, domains);
      if (res.total === 0) {
        onToast(t('proxies.toastCheckInProgress'));
      } else if (res.skipped_in_flight > 0) {
        onToast(
          t('proxies.toastCheckStartedSkipped', {
            total: res.total,
            skipped: res.skipped_in_flight,
          })
        );
      } else if (tier !== 'tier0_liveness' || res.total > 1) {
        onToast(
          t('proxies.toastCheckStarted', {
            total: res.total,
            tier: tierShortLabel(tier),
          })
        );
      }
    } catch (e) {
      setCheckingIds((prev) => {
        const next = new Set(prev);
        notBusy.forEach((id) => next.delete(id));
        return next;
      });
      onToast(t('common.error', { message: localizeApiError(e, t) }));
    }
  };

  const handleRefreshFeedsNow = async () => {
    if (refreshingFeeds) return;
    setRefreshingFeeds(true);
    onToast(t('proxies.toastFeedsLoading'));
    try {
      const f = await api.refreshFeeds();
      onToast(
        t('proxies.toastFeedsLoaded', {
          ipsum: f.ipsum_entries,
          dc: f.datacenter_cidrs,
          vpn: f.vpn_cidrs,
        })
      );
      onRefresh();
    } catch (e) {
      onToast(t('proxies.toastFeedsError', { message: localizeApiError(e, t) }));
    } finally {
      setRefreshingFeeds(false);
    }
  };

  // Precompute slot map by proxy_id for slot hover tooltips
  const slotsByProxy = useMemo(() => {
    const map = new Map<string, SlotView[]>();
    for (const s of slots) {
      if (s.primary_proxy_id) {
        const arr = map.get(s.primary_proxy_id) ?? [];
        arr.push(s);
        map.set(s.primary_proxy_id, arr);
      }
    }
    return map;
  }, [slots]);

  // Filter + Sort
  const filteredAndSorted = useMemo(() => {
    const q = search.trim().toLowerCase();
    const list = proxies.filter((p) => {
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
      if (countryFilter && (p.intel?.country_code ?? '').toUpperCase() !== countryFilter) {
        return false;
      }
      if (asnFilter) {
        const asnKey = p.intel?.asn ? `AS${p.intel.asn}` : '';
        if (asnKey !== asnFilter) return false;
      }
      if (!q) return true;
      const hay = [
        p.label,
        p.host,
        String(p.port),
        p.protocol,
        p.intel?.exit_ip ?? '',
        p.intel?.country_code ?? '',
        p.intel?.city ?? '',
        p.intel?.asn ? `as${p.intel.asn}` : '',
        p.intel?.asn_org ?? '',
        ...p.tags,
      ]
        .join(' ')
        .toLowerCase();
      return hay.includes(q);
    });

    if (!sortState) return list;
    const { key, dir } = sortState;
    const mul = dir === 'asc' ? 1 : -1;

    return [...list].sort((a, b) => {
      switch (key) {
        case 'proxy':
          return a.label.localeCompare(b.label) * mul;
        case 'geo': {
          const ga = `${a.intel?.country_code ?? 'ZZZ'} ${a.intel?.asn_org ?? ''}`;
          const gb = `${b.intel?.country_code ?? 'ZZZ'} ${b.intel?.asn_org ?? ''}`;
          return ga.localeCompare(gb) * mul;
        }
        case 'latency': {
          const pa = getEffectivePing(a, liveProgress[a.id]) ?? 999_999;
          const pb = getEffectivePing(b, liveProgress[b.id]) ?? 999_999;
          return (pa - pb) * mul;
        }
        case 'purity': {
          const fa = liveProgress[a.id]?.fraud_score ?? a.intel?.fraud_score ?? 999;
          const fb = liveProgress[b.id]?.fraud_score ?? b.intel?.fraud_score ?? 999;
          return (fa - fb) * mul;
        }
        case 'slots': {
          const sa = a.active_slots_count / Math.max(1, a.max_slots);
          const sb = b.active_slots_count / Math.max(1, b.max_slots);
          return (sa - sb) * mul;
        }
        case 'expires': {
          const ea = a.expires_at ? new Date(a.expires_at).getTime() : Number.MAX_SAFE_INTEGER;
          const eb = b.expires_at ? new Date(b.expires_at).getTime() : Number.MAX_SAFE_INTEGER;
          return (ea - eb) * mul;
        }
      }
    });
  }, [proxies, search, statusFilter, activeTag, countryFilter, asnFilter, sortState, liveProgress]);

  // Grouping
  const groupedSections = useMemo(() => {
    if (groupBy === 'none') {
      return [{ key: '__all__', title: '', flagCode: null as string | null, items: filteredAndSorted }];
    }
    const map = new Map<string, { title: string; flagCode: string | null; items: ProxyView[] }>();
    for (const p of filteredAndSorted) {
      let gKey = '';
      let title = '';
      let flagCode: string | null = null;
      if (groupBy === 'country') {
        const cc = p.intel?.country_code?.toUpperCase() ?? '';
        gKey = cc || '—';
        const countryName = formatCountryName(cc, p.intel?.country_name, locale);
        title = cc ? `${cc}${countryName ? ` · ${countryName}` : ''}` : t('proxies.noGeo');
        flagCode = cc || null;
      } else if (groupBy === 'asn') {
        gKey = p.intel?.asn ? `AS${p.intel.asn}` : 'no_asn';
        title = p.intel?.asn
          ? `AS${p.intel.asn}${p.intel.asn_org ? ` · ${p.intel.asn_org}` : ''}`
          : t('proxies.noAsn');
      } else if (groupBy === 'status') {
        gKey = p.status;
        title = statusLabel(p.status, t);
      } else {
        const firstTag = p.tags[0];
        gKey = firstTag ?? '__untagged__';
        title = firstTag ? `#${firstTag}` : t('proxies.noTag');
      }
      const entry = map.get(gKey) ?? { title, flagCode, items: [] };
      entry.items.push(p);
      map.set(gKey, entry);
    }
    return Array.from(map.entries())
      .map(([key, v]) => ({ key, ...v }))
      .sort((a, b) => b.items.length - a.items.length || a.title.localeCompare(b.title));
  }, [filteredAndSorted, groupBy, locale, t]);

  // Footer live summary stats
  const footerStats = useMemo(() => {
    const countries = new Set<string>();
    const asns = new Set<number>();
    let pingSum = 0;
    let pingCnt = 0;
    for (const p of filteredAndSorted) {
      if (p.intel?.country_code) countries.add(p.intel.country_code.toUpperCase());
      if (p.intel?.asn) asns.add(p.intel.asn);
      const ms = getEffectivePing(p, liveProgress[p.id]);
      if (ms != null) {
        pingSum += ms;
        pingCnt++;
      }
    }
    return {
      countries: countries.size,
      asns: asns.size,
      avgPing: pingCnt > 0 ? Math.round(pingSum / pingCnt) : null,
    };
  }, [filteredAndSorted, liveProgress]);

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

  const flatRowIndexMap = useMemo(() => {
    const m = new Map<string, number>();
    filteredAndSorted.forEach((p, idx) => m.set(p.id, idx));
    return m;
  }, [filteredAndSorted]);

  const handleCheckboxMouseDown = (
    e: React.MouseEvent,
    idx: number,
    id: string
  ) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();

    if (e.shiftKey && lastClickIndexRef.current !== null) {
      setSelected((prev) => {
        const next = new Set(prev);
        const [start, end] =
          idx > lastClickIndexRef.current!
            ? [lastClickIndexRef.current!, idx]
            : [idx, lastClickIndexRef.current!];
        for (let i = start; i <= end; i++) {
          if (filteredAndSorted[i]) next.add(filteredAndSorted[i].id);
        }
        return next;
      });
      lastClickIndexRef.current = idx;
      return;
    }

    const mode: 'select' | 'deselect' = selected.has(id) ? 'deselect' : 'select';
    const baseSelected = new Set(selected);
    dragSelectRef.current = { mode, startIdx: idx, baseSelected };
    setIsDragSelecting(true);
    lastClickIndexRef.current = idx;

    setSelected(() => {
      const next = new Set(baseSelected);
      if (mode === 'select') next.add(id);
      else next.delete(id);
      return next;
    });
  };

  const handleRowMouseEnter = (idx: number) => {
    const drag = dragSelectRef.current;
    if (!drag) return;
    const [start, end] =
      idx >= drag.startIdx ? [drag.startIdx, idx] : [idx, drag.startIdx];
    const next = new Set(drag.baseSelected);
    for (let i = start; i <= end; i++) {
      const item = filteredAndSorted[i];
      if (!item) continue;
      if (drag.mode === 'select') next.add(item.id);
      else next.delete(item.id);
    }
    setSelected(next);
    lastClickIndexRef.current = idx;
  };

  const toggleAllVisible = () => {
    if (selected.size === filteredAndSorted.length && filteredAndSorted.length > 0) {
      setSelected(new Set());
    } else {
      setSelected(new Set(filteredAndSorted.map((p) => p.id)));
    }
  };

  const toggleGroupSelection = (items: ProxyView[]) => {
    const allIn = items.every((p) => selected.has(p.id));
    setSelected((prev) => {
      const next = new Set(prev);
      for (const p of items) {
        if (allIn) next.delete(p.id);
        else next.add(p.id);
      }
      return next;
    });
  };

  const commitInlineTag = async (proxy: ProxyView) => {
    const clean = inlineTagVal
      .split(/[,\s]+/)
      .map((s) => s.trim().replace(/^#/, '').toLowerCase())
      .filter(Boolean);
    setInlineTagProxyId(null);
    setInlineTagVal('');
    if (clean.length === 0) return;
    const merged = Array.from(new Set([...proxy.tags, ...clean]));
    await api.patchProxy(proxy.id, { tags: merged });
    onToast(t('proxies.toastTagAdded', { label: proxy.label }));
    onRefresh();
  };

  const handleBulkDeleteIds = async (ids: string[]) => {
    if (ids.length === 0) return;
    for (const id of ids) {
      await api.deleteProxy(id);
    }
    const idSet = new Set(ids);
    if (inspectedId && idSet.has(inspectedId)) setInspectedId(null);
    setSelected((prev) => {
      const next = new Set(prev);
      ids.forEach((id) => next.delete(id));
      return next;
    });
    setConfirmDeleteIds([]);
    onToast(tp('proxies.toastDeletedCount', ids.length));
    onRefresh();
  };

  const handleBulkDelete = () => {
    handleBulkDeleteIds(Array.from(selected));
  };

  const handleBulkAddTag = async () => {
    const newTags = bulkTagInput
      .split(/[,\s]+/)
      .map((s) => s.trim().replace(/^#/, '').toLowerCase())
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
    onToast(tp('proxies.toastTagsAddedCount', ids.length));
    onRefresh();
  };

  const handleBulkMetaApply = async () => {
    const ids = Array.from(selected);
    const maxS = parseInt(bulkMetaSlots, 10);
    if (!Number.isFinite(maxS) || maxS < 1) return;
    for (const id of ids) {
      await api.patchProxy(id, { max_slots: maxS });
    }
    setBulkMetaOpen(false);
    setBulkMetaSlots('');
    onToast(t('proxies.toastSlotLimitUpdated', { count: ids.length }));
    onRefresh();
  };

  const handleBulkClearExpiry = async () => {
    const ids = Array.from(selected);
    for (const id of ids) {
      await api.patchProxy(id, { expires_at: null });
    }
    setBulkMetaOpen(false);
    onToast(tp('proxies.toastExpiryCleared', ids.length));
    onRefresh();
  };

  const handleBulkExport = () => {
    const lines = proxies
      .filter((p) => selected.has(p.id))
      .map((p) => `${p.protocol}://${p.host}:${p.port}`);
    navigator.clipboard.writeText(lines.join('\n'));
    onToast(tp('proxies.toastExportedCount', lines.length));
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
        expires_at: null,
        dry_run: false,
        auto_check: importAutoCheck,
      });
      const rep = res.report;
      onToast(
        t('proxies.toastImported', {
          imported: rep?.imported ?? 0,
          updated: rep?.updated ?? 0,
          duplicates: (rep?.skipped_duplicates ?? 0) + res.duplicates_in_batch,
        })
      );
      setImportOpen(false);
      setImportRaw('');
      onRefresh();
    } catch (e) {
      onToast(t('proxies.toastImportError', { message: localizeApiError(e, t) }));
    } finally {
      setBusy(false);
    }
  };

  const openSwapAllPreview = async (proxy: ProxyView) => {
    try {
      const res = await api.swapAllOnProxy(proxy.id, true);
      setSwapModal({ proxy, plan: res.plan });
    } catch (e) {
      onToast(t('common.error', { message: localizeApiError(e, t) }));
    }
  };

  const executeSwapAll = async () => {
    if (!swapModal) return;
    try {
      const res = await api.swapAllOnProxy(swapModal.proxy.id, false);
      onToast(
        t('proxies.toastSwapAllDone', {
          slots: tp('slots.summarySlots', res.plan.length),
          tunnels: tp('proxies.tunnelsCount', res.cancelled_tunnels),
        })
      );
      setSwapModal(null);
      onRefresh();
    } catch (e) {
      onToast(t('common.error', { message: localizeApiError(e, t) }));
    }
  };

  const handleRotate = async (proxy: ProxyView) => {
    onToast(t('proxies.toastRotateSent', { label: proxy.label }));
    try {
      const res = await api.rotateProxy(proxy.id);
      onToast(
        res.ip_changed
          ? t('proxies.toastRotatedOk', {
              before: res.before_ip ?? '?',
              after: res.after_ip ?? '?',
              polls: tp('proxies.pollsCount', res.poll_attempts),
            })
          : t('proxies.toastRotatedUnchanged', { after: res.after_ip ?? '?' })
      );
      onRefresh();
    } catch (e) {
      onToast(t('proxies.toastRotateError', { message: localizeApiError(e, t) }));
    }
  };

  const handleReveal = async (proxy: ProxyView) => {
    try {
      const sec = await api.revealProxy(proxy.id);
      setRevealModal(sec);
    } catch (e) {
      onToast(t('common.error', { message: localizeApiError(e, t) }));
    }
  };

  const hasAnyProviderProxy = useMemo(
    () => proxies.some((p) => p.provider_meta?.provider_kind != null),
    [proxies]
  );

  const visibleColCount =
    3 + (Object.values(columns).filter(Boolean).length);

  // Full Desktop Keyboard QoL (Ctrl+F, Ctrl+A, Ctrl+C, ↑/↓/J/K, Space, R, I, T, Delete, ?, Esc)
  const anyModalOpen =
    importOpen ||
    bulkTagOpen ||
    bulkMetaOpen ||
    Boolean(swapModal) ||
    Boolean(revealModal) ||
    shortcutsOpen ||
    confirmDeleteIds.length > 0;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const inField =
        Boolean(target) &&
        (target!.tagName === 'INPUT' ||
          target!.tagName === 'TEXTAREA' ||
          target!.tagName === 'SELECT' ||
          target!.isContentEditable);
      const mod = e.ctrlKey || e.metaKey;
      const code = e.code;

      // Ctrl+F / Cmd+F (works in both EN and RU keyboard layouts via e.code)
      if (mod && !e.altKey && code === 'KeyF' && !anyModalOpen) {
        e.preventDefault();
        searchInputRef.current?.focus();
        searchInputRef.current?.select();
        return;
      }

      // Escape inside search input: clear search or blur
      if (e.key === 'Escape' && target === searchInputRef.current) {
        e.preventDefault();
        if (search) setSearch('');
        else searchInputRef.current?.blur();
        return;
      }

      if (inField || anyModalOpen) return;

      // Ctrl+A / Cmd+A -> select all visible proxies (or toggle off if all already selected)
      if (mod && !e.altKey && code === 'KeyA') {
        e.preventDefault();
        if (filteredAndSorted.length === 0) return;
        if (selected.size === filteredAndSorted.length) {
          setSelected(new Set());
        } else {
          setSelected(new Set(filteredAndSorted.map((p) => p.id)));
          onToast(tp('proxies.toastSelectedCount', filteredAndSorted.length));
        }
        return;
      }

      // Ctrl+C / Cmd+C (when user hasn't manually highlighted text) -> copy selected or inspected host:port
      if (mod && !e.altKey && code === 'KeyC') {
        const textSel = window.getSelection()?.toString() ?? '';
        if (textSel.length > 0) return;
        const targets =
          selected.size > 0
            ? filteredAndSorted.filter((p) => selected.has(p.id))
            : inspectedProxy
            ? [inspectedProxy]
            : [];
        if (targets.length > 0) {
          e.preventDefault();
          const lines = targets.map((p) => `${p.host}:${p.port}`);
          navigator.clipboard.writeText(lines.join('\n'));
          onToast(
            targets.length === 1
              ? t('proxies.toastCopiedAddr', { addr: lines[0] })
              : tp('proxies.toastCopiedAddrCount', lines.length)
          );
        }
        return;
      }

      if (mod || e.altKey) return;

      // `/` focuses search
      if (e.key === '/') {
        e.preventDefault();
        searchInputRef.current?.focus();
        searchInputRef.current?.select();
        return;
      }

      // `?` opens shortcuts cheat sheet
      if (e.key === '?') {
        e.preventDefault();
        setShortcutsOpen(true);
        return;
      }

      // `Esc` layered dismiss
      if (e.key === 'Escape') {
        if (ctxMenu) setCtxMenu(null);
        else if (colsMenu) setColsMenu(null);
        else if (viewMenuOpen) {
          setViewMenuOpen(false);
          setViewSubmenu(null);
        } else if (dockCheckOpen) setDockCheckOpen(false);
        else if (inspectedId) setInspectedId(null);
        else if (selected.size > 0) setSelected(new Set());
        return;
      }

      // `↑`/`↓` or `j`/`k` navigate inspected proxy row
      if (e.key === 'ArrowDown' || code === 'KeyJ') {
        if (filteredAndSorted.length === 0) return;
        e.preventDefault();
        const curIdx = inspectedId ? flatRowIndexMap.get(inspectedId) ?? -1 : -1;
        const nextIdx = Math.min(filteredAndSorted.length - 1, curIdx + 1);
        setInspectedId(filteredAndSorted[nextIdx].id);
        return;
      }
      if (e.key === 'ArrowUp' || code === 'KeyK') {
        if (filteredAndSorted.length === 0) return;
        e.preventDefault();
        const curIdx = inspectedId
          ? flatRowIndexMap.get(inspectedId) ?? filteredAndSorted.length
          : filteredAndSorted.length;
        const prevIdx = Math.max(0, curIdx - 1);
        setInspectedId(filteredAndSorted[prevIdx].id);
        return;
      }

      // `Space` toggles selection checkbox of currently inspected proxy
      if (e.key === ' ' && inspectedId) {
        e.preventDefault();
        setSelected((prev) => {
          const next = new Set(prev);
          if (next.has(inspectedId)) next.delete(inspectedId);
          else next.add(inspectedId);
          return next;
        });
        return;
      }

      // `r` checks selected proxies (or currently inspected proxy)
      if (code === 'KeyR') {
        const ids =
          selected.size > 0
            ? Array.from(selected)
            : inspectedId
            ? [inspectedId]
            : [];
        if (ids.length > 0) {
          e.preventDefault();
          runCheckWithTier(ids, checkTier);
        }
        return;
      }

      // `i` opens bulk import modal
      if (code === 'KeyI') {
        e.preventDefault();
        setImportOpen(true);
        return;
      }

      // `t` adds tags (bulk modal if multiple selected, inline input if inspected)
      if (code === 'KeyT') {
        if (selected.size > 0) {
          e.preventDefault();
          setBulkTagOpen(true);
        } else if (inspectedId) {
          e.preventDefault();
          setInlineTagProxyId(inspectedId);
          setInlineTagVal('');
        }
        return;
      }

      // `Delete` / `Backspace` prompts delete confirmation for selected or inspected proxy
      if (e.key === 'Delete' || e.key === 'Backspace') {
        const ids =
          selected.size > 0
            ? Array.from(selected)
            : inspectedId
            ? [inspectedId]
            : [];
        if (ids.length > 0) {
          e.preventDefault();
          setConfirmDeleteIds(ids);
        }
      }
    };

    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [
    anyModalOpen,
    search,
    filteredAndSorted,
    selected,
    inspectedId,
    inspectedProxy,
    flatRowIndexMap,
    ctxMenu,
    colsMenu,
    viewMenuOpen,
    dockCheckOpen,
    checkTier,
    checkingIds,
    t,
    tp,
  ]);

  return (
    <>
      {/* Compact Command Header */}
      <header className="command-bar">
        <div className="command-left">
          <span className="page-title">{t('proxies.title')}</span>
          {activeTag && (
            <button
              type="button"
              className="pill pill-blue"
              onClick={onClearTag}
              title={t('proxies.clearTagTitle')}
            >
              #{activeTag} <X size={11} />
            </button>
          )}
          {countryFilter && (
            <button
              type="button"
              className="pill pill-blue"
              onClick={() => setCountryFilter(null)}
              title={t('proxies.clearCountryTitle')}
            >
              <CountryFlag code={countryFilter} /> {countryFilter} <X size={11} />
            </button>
          )}
          {asnFilter && (
            <button
              type="button"
              className="pill pill-blue mono"
              onClick={() => setAsnFilter(null)}
              title={t('proxies.clearAsnTitle')}
            >
              {asnFilter} <X size={11} />
            </button>
          )}
          <div className="segmented" role="tablist" aria-label={t('proxies.statusFilterAria')}>
            {(
              [
                ['all', t('proxies.filterAll', { count: proxies.length })],
                ['active', t('proxies.filterActive')],
                ['degraded', t('proxies.filterDegraded')],
                ['dead', t('proxies.filterDead')],
                ['banned', t('proxies.filterBanned')],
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
              title={t('proxies.searchTitle')}
              placeholder={t('proxies.searchPlaceholder')}
              value={search}
              onChange={(e) => setSearch(e.target.value)}
            />
            <span className="search-kbd">/</span>
          </div>

          <div className="popover-wrap" onClick={(e) => e.stopPropagation()}>
            <button
              type="button"
              className="btn"
              style={
                groupBy !== 'none' || sortState !== null
                  ? { borderColor: 'var(--border-strong)', background: 'var(--bg-active)' }
                  : undefined
              }
              onClick={() => {
                setViewMenuOpen((v) => !v);
                setViewSubmenu(null);
                setColsMenu(null);
                setCtxMenu(null);
              }}
              title={t('proxies.viewMenuTitle')}
              aria-expanded={viewMenuOpen}
            >
              <SlidersHorizontal size={13} />
            </button>

            {viewMenuOpen && (
              <div className="ag-menu ag-menu-popover" role="menu">
                <div
                  className={`ag-menu-item ${viewSubmenu === 'group' ? 'active' : ''}`}
                  onMouseEnter={() => setViewSubmenu('group')}
                  onClick={() => setViewSubmenu(viewSubmenu === 'group' ? null : 'group')}
                >
                  <span>{t('proxies.groupBy')}</span>
                  <span className="ag-menu-val">
                    <span>{groupLabel(groupBy, t)}</span>
                    <ChevronRight size={13} />
                  </span>
                  {viewSubmenu === 'group' && (
                    <div className="ag-submenu" onClick={(e) => e.stopPropagation()}>
                      {(
                        [
                          ['none', t('proxies.group.none')],
                          ['country', t('proxies.group.country')],
                          ['asn', t('proxies.group.asn')],
                          ['status', t('proxies.group.status')],
                          ['tag', t('proxies.group.tag')],
                        ] as const
                      ).map(([k, lbl]) => (
                        <button
                          key={k}
                          type="button"
                          className="ag-menu-item"
                          onClick={() => {
                            changeGroupBy(k);
                            setViewMenuOpen(false);
                            setViewSubmenu(null);
                          }}
                        >
                          <span>{lbl}</span>
                          {groupBy === k && <Check size={13} />}
                        </button>
                      ))}
                    </div>
                  )}
                </div>

                <div
                  className={`ag-menu-item ${viewSubmenu === 'sort' ? 'active' : ''}`}
                  onMouseEnter={() => setViewSubmenu('sort')}
                  onClick={() => setViewSubmenu(viewSubmenu === 'sort' ? null : 'sort')}
                >
                  <span>{t('proxies.sortBy')}</span>
                  <span className="ag-menu-val">
                    <span>{sortLabel(sortState, t)}</span>
                    <ChevronRight size={13} />
                  </span>
                  {viewSubmenu === 'sort' && (
                    <div className="ag-submenu" onClick={(e) => e.stopPropagation()}>
                      <button
                        type="button"
                        className="ag-menu-item"
                        onClick={() => {
                          setSortState(null);
                          try {
                            localStorage.removeItem('pm_sort_v1');
                          } catch {
                            // ignore
                          }
                          setViewMenuOpen(false);
                          setViewSubmenu(null);
                        }}
                      >
                        <span>{t('proxies.sort.default')}</span>
                        {sortState === null && <Check size={13} />}
                      </button>
                      {(
                        [
                          ['latency', t('proxies.sort.latency')],
                          ['purity', t('proxies.sort.purity')],
                          ['geo', t('proxies.sort.geo')],
                          ['slots', t('proxies.sort.slots')],
                          ['expires', t('proxies.sort.expires')],
                          ['proxy', t('proxies.sort.proxy')],
                        ] as const
                      ).map(([k, lbl]) => (
                        <button
                          key={k}
                          type="button"
                          className="ag-menu-item"
                          onClick={() => {
                            toggleSort(k);
                            setViewMenuOpen(false);
                            setViewSubmenu(null);
                          }}
                        >
                          <span>{lbl}</span>
                          {sortState?.key === k &&
                            (sortState.dir === 'asc' ? (
                              <ArrowUp size={12} />
                            ) : (
                              <ArrowDown size={12} />
                            ))}
                        </button>
                      ))}
                    </div>
                  )}
                </div>

                <div className="ag-menu-sep" />

                <div
                  className={`ag-menu-item ${viewSubmenu === 'cols' ? 'active' : ''}`}
                  onMouseEnter={() => setViewSubmenu('cols')}
                  onClick={() => setViewSubmenu(viewSubmenu === 'cols' ? null : 'cols')}
                >
                  <span>{t('proxies.columns')}</span>
                  <span className="ag-menu-val">
                    <span>
                      {Object.values(columns).filter(Boolean).length}/{COLUMN_KEYS.length}
                    </span>
                    <ChevronRight size={13} />
                  </span>
                  {viewSubmenu === 'cols' && (
                    <div className="ag-submenu" style={{ minWidth: 204 }} onClick={(e) => e.stopPropagation()}>
                      {COLUMN_KEYS.map((key) => (
                        <button
                          key={key}
                          type="button"
                          className="ag-menu-item"
                          onClick={() => toggleColumn(key)}
                        >
                          <span>{columnLabel(key, t)}</span>
                          <span className={`ag-toggle ${columns[key] ? 'on' : ''}`} />
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              </div>
            )}
          </div>

          <button type="button" className="btn btn-primary" onClick={() => setImportOpen(true)}>
            <Plus size={14} /> {t('proxies.importBtn')}
          </button>
        </div>
      </header>

      {checkBanner && checkBanner.total > 0 && (
        <div
          className="thin-progress"
          title={t('proxies.checkProgressTitle', {
            completed: checkBanner.completed,
            total: checkBanner.total,
          })}
        >
          <div
            className="thin-progress-fill"
            style={{ width: `${(checkBanner.completed / checkBanner.total) * 100}%` }}
          />
        </div>
      )}

      <div className="split-body">
        <div className={`table-pane ${isDragSelecting ? 'is-drag-selecting' : ''}`}>
          <div tabIndex={0} role="region" aria-label={t('proxies.tableAria')} className="grid-scroll">
            {filteredAndSorted.length === 0 ? (
              <div className="empty-state">
                <div style={{ fontWeight: 500, color: 'var(--text)' }}>
                  {proxies.length === 0
                    ? t('proxies.emptyTitle')
                    : t('proxies.emptyFilteredTitle')}
                </div>
                <div style={{ fontSize: 12.5, maxWidth: 420 }}>
                  {proxies.length === 0
                    ? t('proxies.emptyDesc')
                    : t('proxies.emptyFilteredDesc')}
                </div>
                {proxies.length === 0 && (
                  <>
                    <button
                      type="button"
                      className="btn btn-primary"
                      style={{ marginTop: 4 }}
                      onClick={() => setImportOpen(true)}
                    >
                      <Plus size={14} /> {t('proxies.importEmptyBtn')}
                    </button>
                    <div
                      className="row-flex muted"
                      style={{ marginTop: 8, gap: 6, fontSize: 12 }}
                    >
                      <ShardXIcon size={12} />
                      <span>{t('proxies.emptyShardXBefore')}</span>
                      <a
                        href={SHARDX_REF_URL}
                        target="_blank"
                        rel="noopener noreferrer"
                        className="row-flex"
                        style={{
                          gap: 4,
                          color: 'var(--text-sec)',
                          textDecoration: 'underline',
                          textUnderlineOffset: 2,
                        }}
                      >
                        {t('proxies.emptyShardXLink')}
                        <ExternalLink size={11} />
                      </a>
                    </div>
                  </>
                )}
              </div>
            ) : (
              <table className="data-grid">
                <thead
                  onContextMenu={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    const x = Math.min(e.clientX, window.innerWidth - 244);
                    const y = Math.min(e.clientY, window.innerHeight - 290);
                    setCtxMenu(null);
                    setViewMenuOpen(false);
                    setColsMenu({ x: Math.max(8, x), y: Math.max(8, y) });
                  }}
                >
                  <tr>
                    <th style={{ width: 34 }}>
                      <input
                        type="checkbox"
                        aria-label={t('proxies.selectAllAria')}
                        checked={
                          filteredAndSorted.length > 0 && selected.size === filteredAndSorted.length
                        }
                        onChange={toggleAllVisible}
                      />
                    </th>
                    <SortTh label={t('proxies.col.proxy')} sortKey="proxy" active={sortState} onSort={toggleSort} />
                    {columns.geo && (
                      <SortTh label={t('proxies.col.geo')} sortKey="geo" active={sortState} onSort={toggleSort} />
                    )}
                    {columns.latency && (
                      <SortTh label={t('proxies.col.latency')} sortKey="latency" active={sortState} onSort={toggleSort} />
                    )}
                    {columns.purity && (
                      <SortTh label={t('proxies.col.purity')} sortKey="purity" active={sortState} onSort={toggleSort} />
                    )}
                    {columns.slots && (
                      <SortTh label={t('proxies.col.slots')} sortKey="slots" active={sortState} onSort={toggleSort} />
                    )}
                    {columns.tags && <th>{t('proxies.col.tags')}</th>}
                    {columns.domains && <th>{t('proxies.col.domains')}</th>}
                    {columns.expires && (
                      <SortTh label={t('proxies.col.expires')} sortKey="expires" active={sortState} onSort={toggleSort} />
                    )}
                    <th style={{ width: 76, textAlign: 'right' }}>
                      <button
                        type="button"
                        className={`btn-icon thead-cols-btn ${colsMenu ? 'open' : ''}`}
                        title={t('proxies.columnsTitle')}
                        onClick={(e) => {
                          e.stopPropagation();
                          if (colsMenu) {
                            setColsMenu(null);
                            return;
                          }
                          const rect = e.currentTarget.getBoundingClientRect();
                          setCtxMenu(null);
                          setViewMenuOpen(false);
                          setColsMenu({
                            x: Math.max(8, Math.min(rect.right - 224, window.innerWidth - 236)),
                            y: Math.min(rect.bottom + 6, window.innerHeight - 290),
                          });
                        }}
                      >
                        <Columns3 size={13} />
                      </button>
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {groupedSections.map((group) => {
                    const isCollapsed = collapsedGroups.has(group.key);
                    const allGroupSelected =
                      group.items.length > 0 && group.items.every((p) => selected.has(p.id));
                    const groupAvgPing = computeAvgPing(group.items, liveProgress);

                    return (
                      <Fragment key={group.key}>
                        {groupBy !== 'none' && (
                          <tr
                            className="group-header-row"
                            onClick={() =>
                              setCollapsedGroups((prev) => {
                                const next = new Set(prev);
                                if (next.has(group.key)) next.delete(group.key);
                                else next.add(group.key);
                                return next;
                              })
                            }
                          >
                            <td
                              onClick={(e) => {
                                e.stopPropagation();
                                toggleGroupSelection(group.items);
                              }}
                            >
                              <input
                                type="checkbox"
                                checked={allGroupSelected}
                                aria-label={t('proxies.selectGroupAria', { title: group.title })}
                                onChange={() => {}}
                              />
                            </td>
                            <td colSpan={visibleColCount - 1}>
                              <div className="group-header-inner">
                                {isCollapsed ? <ChevronRight size={13} /> : <ChevronDown size={13} />}
                                {group.flagCode && <CountryFlag code={group.flagCode} />}
                                <span className="group-title">{group.title}</span>
                                <span className="pill mono">{group.items.length}</span>
                                {groupAvgPing != null && (
                                  <span className="muted mono" style={{ fontSize: 11 }}>
                                    {t('proxies.avgPing', { ms: groupAvgPing })}
                                  </span>
                                )}
                              </div>
                            </td>
                          </tr>
                        )}

                        {!isCollapsed &&
                          group.items.map((p) => {
                            const idx = flatRowIndexMap.get(p.id) ?? 0;
                            const live = liveProgress[p.id];
                            const effStatus = live?.status ?? p.status;
                            const exitIp = live?.exit_ip ?? p.intel?.exit_ip;
                            const cc = live?.country_code ?? p.intel?.country_code;
                            const ping = getEffectivePing(p, live);
                            const fraud = live?.fraud_score ?? p.intel?.fraud_score;
                            const isSelected = selected.has(p.id);
                            const isInspected = inspectedId === p.id;
                            const badDomains = p.domain_health.filter((d) => d.state !== 'healthy');
                            const hasCustomLabel =
                              p.label.trim().length > 0 && p.label.trim() !== `${p.host}:${p.port}`;
                            const exitDiffers = Boolean(exitIp && exitIp !== p.host);
                            const bound = slotsByProxy.get(p.id) ?? [];
                            const slotRatio = Math.min(1, p.active_slots_count / Math.max(1, p.max_slots));
                            const ipTypeShort = formatIpTypeShort(p.intel?.ip_type);
                            const purityIsUnverified =
                              !feedsLoaded &&
                              (fraud == null || fraud === 0) &&
                              (p.intel?.blocklist_hits.length ?? 0) === 0;

                            return (
                              <tr
                                key={p.id}
                                className={
                                  isInspected ? 'row-inspected' : isSelected ? 'row-selected' : undefined
                                }
                                onMouseEnter={() => handleRowMouseEnter(idx)}
                                onClick={() => setInspectedId(isInspected ? null : p.id)}
                                onContextMenu={(e) => {
                                  e.preventDefault();
                                  const x = Math.min(e.clientX, window.innerWidth - 210);
                                  const y = Math.min(e.clientY, window.innerHeight - 290);
                                  setCtxMenu({ x: Math.max(8, x), y: Math.max(8, y), proxy: p });
                                }}
                              >
                                <td
                                  className="cb-cell"
                                  onMouseDown={(e) => handleCheckboxMouseDown(e, idx, p.id)}
                                  onClick={(e) => e.stopPropagation()}
                                >
                                  <input
                                    type="checkbox"
                                    aria-label={t('proxies.selectProxyAria', { label: p.label })}
                                    checked={isSelected}
                                    readOnly
                                    style={{ pointerEvents: 'none' }}
                                  />
                                </td>

                                <td>
                                  <div className="row-flex" style={{ flexWrap: 'nowrap', gap: 8 }}>
                                    <StatusDot status={effStatus} t={t} />
                                    <div style={{ minWidth: 0 }}>
                                      <div className="proxy-primary-line">
                                        {hasAnyProviderProxy && (
                                          <span
                                            className="sec"
                                            style={{
                                              display: 'inline-flex',
                                              alignItems: 'center',
                                              justifyContent: 'center',
                                              width: 14,
                                              flexShrink: 0,
                                            }}
                                            title={
                                              p.provider_meta?.provider_kind === 'shardx'
                                                ? `ShardX${
                                                    p.provider_meta.order_id
                                                      ? ` #${p.provider_meta.order_id}`
                                                      : ''
                                                  }`
                                                : undefined
                                            }
                                          >
                                            {p.provider_meta?.provider_kind === 'shardx' && (
                                              <ShardXIcon size={12} />
                                            )}
                                          </span>
                                        )}
                                        <span
                                          className="pill mono"
                                          style={{
                                            fontSize: 10,
                                            minWidth: 38,
                                            justifyContent: 'center',
                                          }}
                                        >
                                          {p.protocol}
                                        </span>
                                        {hasCustomLabel ? (
                                          <span style={{ fontWeight: 500 }}>{p.label}</span>
                                        ) : (
                                          <span className="mono">
                                            <span style={{ fontWeight: 500 }}>{p.host}</span>
                                            <span className="muted">:{p.port}</span>
                                          </span>
                                        )}
                                        {p.has_rotation_url && (
                                          <span className="pill pill-blue" style={{ fontSize: 10 }}>
                                            mob
                                          </span>
                                        )}
                                        {p.provider_meta?.del_np && (
                                          <span
                                            className="pill pill-red"
                                            style={{ fontSize: 10 }}
                                            title={t('proxies.delNpTitle')}
                                          >
                                            del-np
                                          </span>
                                        )}
                                        {p.provider_meta?.p0f_signature && (
                                          <span
                                            className="pill mono"
                                            style={{ fontSize: 10 }}
                                            title={t('proxies.p0fTitle', { sig: p.provider_meta.p0f_signature })}
                                          >
                                            {p.provider_meta.p0f_signature}
                                          </span>
                                        )}
                                      </div>
                                      {hasCustomLabel && (
                                        <div className="mono muted" style={{ fontSize: 11 }}>
                                          {p.host}:{p.port}
                                        </div>
                                      )}
                                    </div>
                                  </div>
                                </td>

                                {/* Geo / ASN cell — SVG flag, clickable filters, exit IP only when NAT/mobile */}
                                {columns.geo && (
                                  <td
                                    onClick={(e) => {
                                      e.stopPropagation();
                                    }}
                                  >
                                    <div className="geo-top-line">
                                      {cc ? (
                                        <button
                                          type="button"
                                          className="inline-filter-btn"
                                          title={t('proxies.filterByCountryTitle', {
                                            country:
                                              formatCountryName(cc, p.intel?.country_name, locale) ?? cc,
                                          })}
                                          onClick={() =>
                                            setCountryFilter(
                                              countryFilter === cc.toUpperCase() ? null : cc.toUpperCase()
                                            )
                                          }
                                        >
                                          <CountryFlag code={cc} />
                                          <span className="mono" style={{ fontWeight: 500 }}>
                                            {cc}
                                          </span>
                                          {p.intel?.city && (
                                            <span className="sec">{p.intel.city}</span>
                                          )}
                                        </button>
                                      ) : (
                                        <span className="muted">—</span>
                                      )}
                                      {exitDiffers && (
                                        <span
                                          className="mono muted"
                                          style={{ fontSize: 11 }}
                                          title={t('proxies.exitDiffersTitle')}
                                        >
                                          → {exitIp}
                                        </span>
                                      )}
                                    </div>
                                    {p.intel?.asn_org && (
                                      <button
                                        type="button"
                                        className="inline-filter-btn muted asn-line"
                                        title={t('proxies.filterByAsnTitle', {
                                          asn: p.intel.asn ? `AS${p.intel.asn}` : p.intel.asn_org,
                                        })}
                                        onClick={() => {
                                          if (p.intel?.asn) {
                                            const k = `AS${p.intel.asn}`;
                                            setAsnFilter(asnFilter === k ? null : k);
                                          }
                                        }}
                                      >
                                        {p.intel.asn ? `AS${p.intel.asn} ` : ''}
                                        {p.intel.asn_org}
                                      </button>
                                    )}
                                  </td>
                                )}

                                {/* Adaptive Click-to-Ping cell with speed bar */}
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
                                      title={formatPingTooltip(p, live, locale, t)}
                                      disabled={checkingIds.has(p.id)}
                                      onClick={() => runCheckWithTier([p.id], 'tier0_liveness')}
                                    >
                                      {checkingIds.has(p.id) ? (
                                        <RefreshCw size={12} className="pm-spin muted" />
                                      ) : ping != null ? (
                                        <span className="ping-wrap">
                                          <span style={{ color: pingColor(ping) }}>
                                            {ping} {t('unit.ms')}
                                          </span>
                                          <span className="ping-bar">
                                            <span
                                              className="ping-bar-fill"
                                              style={{
                                                width: `${Math.min(100, Math.max(12, Math.round((ping / 400) * 100)))}%`,
                                                background: pingColor(ping),
                                              }}
                                            />
                                          </span>
                                        </span>
                                      ) : (
                                        <span className="muted">—</span>
                                      )}
                                    </button>
                                  </td>
                                )}

                                {/* Honest Purity + IP Type (ISP / DC / MOB) */}
                                {columns.purity && (
                                  <td
                                    onClick={(e) => {
                                      if (purityIsUnverified) {
                                        e.stopPropagation();
                                        handleRefreshFeedsNow();
                                      }
                                    }}
                                  >
                                    <div className="row-flex" style={{ gap: 4, flexWrap: 'nowrap' }}>
                                      {purityIsUnverified ? (
                                        <button
                                          type="button"
                                          className="pill mono"
                                          style={{ cursor: 'pointer' }}
                                          title={t('proxies.purityUnverifiedTitle')}
                                          disabled={refreshingFeeds}
                                        >
                                          {refreshingFeeds ? '...' : t('common.na')}
                                        </button>
                                      ) : fraud != null ? (
                                        <span
                                          className={`pill mono ${
                                            fraud <= 20
                                              ? 'pill-green'
                                              : fraud <= 50
                                              ? 'pill-amber'
                                              : 'pill-red'
                                          }`}
                                          title={
                                            p.intel?.blocklist_hits.length
                                              ? t('proxies.purityMatchesTitle', {
                                                  hits: p.intel.blocklist_hits.join(', '),
                                                })
                                              : t('proxies.purityCleanTitle')
                                          }
                                        >
                                          {fraud}
                                          {p.intel && p.intel.blocklist_hits.length > 0
                                            ? ` · ${p.intel.blocklist_hits.length}`
                                            : ''}
                                        </span>
                                      ) : (
                                        <span className="muted">—</span>
                                      )}
                                      {ipTypeShort && (
                                        <span
                                          className={`pill mono ${
                                            ipTypeShort === 'ISP'
                                              ? 'pill-green'
                                              : ipTypeShort === 'MOB'
                                              ? 'pill-blue'
                                              : ''
                                          }`}
                                          style={{ fontSize: 10 }}
                                        >
                                          {ipTypeShort}
                                        </span>
                                      )}
                                    </div>
                                  </td>
                                )}

                                {/* Slots occupancy bar + tooltip */}
                                {columns.slots && (
                                  <td
                                    className="mono"
                                    title={
                                      bound.length > 0
                                        ? bound.map((s) => `${s.project_slug}: ${s.label}`).join('\n')
                                        : t('common.free')
                                    }
                                  >
                                    <div className="slot-cell">
                                      <span
                                        className={
                                          p.active_slots_count >= p.max_slots ? 'pill pill-amber' : 'sec'
                                        }
                                      >
                                        {p.active_slots_count}/{p.max_slots}
                                      </span>
                                      <span className="slot-bar">
                                        <span
                                          className="slot-bar-fill"
                                          style={{
                                            width: `${Math.round(slotRatio * 100)}%`,
                                            background:
                                              slotRatio >= 1
                                                ? 'var(--amber)'
                                                : slotRatio > 0
                                                ? 'var(--blue)'
                                                : 'transparent',
                                          }}
                                        />
                                      </span>
                                    </div>
                                  </td>
                                )}

                                {columns.tags && (
                                  <td
                                    onClick={(e) => {
                                      e.stopPropagation();
                                    }}
                                  >
                                    {inlineTagProxyId === p.id ? (
                                      <input
                                        className="inline-tag-input mono"
                                        autoFocus
                                        placeholder={t('proxies.tagPlaceholder')}
                                        value={inlineTagVal}
                                        onChange={(e) => setInlineTagVal(e.target.value)}
                                        onBlur={() => commitInlineTag(p)}
                                        onKeyDown={(e) => {
                                          if (e.key === 'Enter') commitInlineTag(p);
                                          if (e.key === 'Escape') {
                                            setInlineTagProxyId(null);
                                            setInlineTagVal('');
                                          }
                                        }}
                                      />
                                    ) : (
                                      <div className="row-flex" style={{ gap: 4 }}>
                                        {p.tags.slice(0, 3).map((tag) => (
                                          <span key={tag} className="pill">
                                            #{tag}
                                          </span>
                                        ))}
                                        {p.tags.length > 3 && (
                                          <span className="muted" style={{ fontSize: 11 }}>
                                            +{p.tags.length - 3}
                                          </span>
                                        )}
                                        <button
                                          type="button"
                                          className="hover-add-btn"
                                          title={t('proxies.addTagTitle')}
                                          onClick={() => {
                                            setInlineTagProxyId(p.id);
                                            setInlineTagVal('');
                                          }}
                                        >
                                          {t('proxies.addTagBtn')}
                                        </button>
                                      </div>
                                    )}
                                  </td>
                                )}

                                {columns.domains && (
                                  <td>
                                    {badDomains.length === 0 ? (
                                      <span className="muted" style={{ fontSize: 11.5 }}>
                                        {p.domain_health.length > 0
                                          ? t('proxies.domainsOk', { count: p.domain_health.length })
                                          : '—'}
                                      </span>
                                    ) : (
                                      <div className="row-flex" style={{ gap: 4 }}>
                                        {badDomains.slice(0, 2).map((d) => (
                                          <span
                                            key={d.domain_key}
                                            className={`pill ${
                                              d.state === 'banned' ? 'pill-red' : 'pill-amber'
                                            }`}
                                            title={formatDomainPillTooltip(d, locale, t)}
                                          >
                                            {d.domain_key}
                                          </span>
                                        ))}
                                        {badDomains.length > 2 && (
                                          <span
                                            className="muted mono"
                                            style={{ fontSize: 10.5 }}
                                            title={badDomains
                                              .slice(2)
                                              .map((d) => formatDomainPillTooltip(d, locale, t))
                                              .join('\n')}
                                          >
                                            +{badDomains.length - 2}
                                          </span>
                                        )}
                                      </div>
                                    )}
                                  </td>
                                )}

                                {columns.expires && (
                                  <td className="mono sec" style={{ fontSize: 11.5 }}>
                                    {p.expires_at ? (
                                      <div className="row-flex" style={{ gap: 4, flexWrap: 'nowrap' }}>
                                        <span
                                          style={{
                                            color:
                                              p.provider_meta?.del_np
                                                ? 'var(--red)'
                                                : !p.provider_meta?.auto_renewal &&
                                                  isExpiringSoon(p.expires_at)
                                                ? 'var(--amber)'
                                                : undefined,
                                          }}
                                          title={formatDateTime(p.expires_at, locale)}
                                        >
                                          {formatExpiry(p.expires_at, t)}
                                        </span>
                                        {p.provider_meta?.auto_renewal && !p.provider_meta?.del_np && (
                                          <span
                                            className="muted"
                                            style={{ fontSize: 10 }}
                                            title={t('proxies.autoRenewTitle')}
                                          >
                                            {t('proxies.autoShort')}
                                          </span>
                                        )}
                                      </div>
                                    ) : (
                                      <span className="muted">—</span>
                                    )}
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
                                      title={
                                        checkingIds.has(p.id)
                                          ? t('proxies.checkingTitle')
                                          : t('proxies.checkTitle')
                                      }
                                      disabled={checkingIds.has(p.id)}
                                      onClick={() => runCheckWithTier([p.id], checkTier)}
                                    >
                                      <RefreshCw
                                        size={13}
                                        className={checkingIds.has(p.id) ? 'pm-spin' : undefined}
                                      />
                                    </button>
                                    <button
                                      type="button"
                                      className="btn-icon"
                                      title={t('proxies.hotSwapTitle')}
                                      onClick={() => openSwapAllPreview(p)}
                                    >
                                      <ArrowLeftRight size={13} />
                                    </button>
                                  </div>
                                </td>
                              </tr>
                            );
                          })}
                      </Fragment>
                    );
                  })}
                </tbody>
              </table>
            )}
          </div>

          <footer className="table-footer mono">
            <span>
              {t('proxies.footerShown', {
                shown: filteredAndSorted.length,
                total: proxies.length,
              })}
            </span>
            {footerStats.avgPing != null && (
              <span>{t('proxies.avgPing', { ms: footerStats.avgPing })}</span>
            )}
            <span>{tp('proxies.footerCountries', footerStats.countries)}</span>
            <span>{t('proxies.footerAsns', { count: footerStats.asns })}</span>
            {!feedsLoaded && (
              <button
                type="button"
                className="footer-link-btn"
                onClick={handleRefreshFeedsNow}
                disabled={refreshingFeeds}
              >
                {refreshingFeeds
                  ? t('proxies.footerDownloadingFeeds')
                  : t('proxies.footerDownloadFeeds')}
              </button>
            )}
            <button
              type="button"
              className="footer-link-btn"
              style={{ marginLeft: feedsLoaded ? 'auto' : 12, color: 'var(--text-muted)' }}
              onClick={() => setShortcutsOpen(true)}
              title={t('proxies.footerShortcutsTitle')}
            >
              {t('proxies.footerShortcuts')}
            </button>
          </footer>

          {selected.size > 0 && (
            <div className="bulk-dock" role="toolbar" aria-label={t('proxies.bulkToolbarAria')}>
              <span className="bulk-count mono">
                {t('proxies.bulkSelected', { count: selected.size })}
              </span>

              <div className="split-btn-group" onClick={(e) => e.stopPropagation()}>
                <button
                  type="button"
                  className="btn btn-xs split-btn-main"
                  onClick={() => {
                    setDockCheckOpen(false);
                    runCheckWithTier(Array.from(selected), checkTier);
                  }}
                >
                  <RefreshCw
                    size={12}
                    className={
                      Array.from(selected).some((id) => checkingIds.has(id)) ? 'pm-spin' : undefined
                    }
                  />{' '}
                  {t('proxies.bulkCheckBtn', { tier: tierShortLabel(checkTier) })}
                </button>
                <button
                  type="button"
                  className="btn btn-xs split-btn-caret"
                  title={t('proxies.bulkChooseTierTitle')}
                  aria-expanded={dockCheckOpen}
                  onClick={() => setDockCheckOpen((v) => !v)}
                >
                  <ChevronUp size={12} />
                </button>

                {dockCheckOpen && (
                  <div className="ag-menu dock-check-menu" role="menu">
                    <div className="ag-menu-header">
                      {t('proxies.bulkCheckModeHeader', { count: selected.size })}
                    </div>
                    {(
                      [
                        ['tier0_liveness', t('proxies.tier0Title'), t('proxies.tier0Desc')],
                        ['tier1_intel', t('proxies.tier1Title'), t('proxies.tier1Desc')],
                        ['tier2_fraud', t('proxies.tier2Title'), t('proxies.tier2Desc')],
                      ] as const
                    ).map(([tier, title, desc]) => (
                      <button
                        key={tier}
                        type="button"
                        className="ag-tier-item"
                        onClick={() => {
                          setCheckTier(tier);
                          setDockCheckOpen(false);
                          runCheckWithTier(Array.from(selected), tier);
                        }}
                      >
                        <span>
                          <span style={{ fontWeight: 500 }}>{title}</span>
                          <span className="ag-tier-desc">{desc}</span>
                        </span>
                        {checkTier === tier && <Check size={13} />}
                      </button>
                    ))}
                    <div className="ag-menu-sep" />
                    <div style={{ padding: '6px 8px 6px', display: 'flex', flexDirection: 'column', gap: 6 }}>
                      <span style={{ fontSize: 11.5, fontWeight: 500 }}>
                        {t('proxies.tier3Title')}
                      </span>
                      <div className="row-flex" style={{ flexWrap: 'nowrap', gap: 5 }}>
                        <input
                          className="input mono"
                          style={{ flex: 1, minWidth: 0, height: 26, fontSize: 11.5 }}
                          placeholder={t('proxies.tier3Placeholder')}
                          value={probeDomains}
                          onChange={(e) => setProbeDomains(e.target.value)}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter' && probeDomains.trim()) {
                              setCheckTier('tier3_domains');
                              setDockCheckOpen(false);
                              runCheckWithTier(Array.from(selected), 'tier3_domains');
                            }
                          }}
                        />
                        <button
                          type="button"
                          className="btn btn-xs btn-primary"
                          disabled={!probeDomains.trim()}
                          onClick={() => {
                            setCheckTier('tier3_domains');
                            setDockCheckOpen(false);
                            runCheckWithTier(Array.from(selected), 'tier3_domains');
                          }}
                        >
                          {t('proxies.runBtn')}
                        </button>
                      </div>
                    </div>
                  </div>
                )}
              </div>

              <button type="button" className="btn btn-xs" onClick={() => setBulkTagOpen(true)}>
                <Tag size={12} /> {t('proxies.bulkTagsBtn')}
              </button>
              <button type="button" className="btn btn-xs" onClick={() => setBulkMetaOpen(true)}>
                <SlidersHorizontal size={12} /> {t('proxies.bulkSlotLimitBtn')}
              </button>
              <button type="button" className="btn btn-xs" onClick={handleBulkExport}>
                <Download size={12} /> {t('proxies.bulkExportBtn')}
              </button>
              <button type="button" className="btn btn-xs btn-danger" onClick={handleBulkDelete}>
                <Trash2 size={12} /> {t('proxies.bulkDeleteBtn')}
              </button>
              <button
                type="button"
                className="btn-icon"
                title={t('proxies.clearSelectionTitle')}
                onClick={() => setSelected(new Set())}
              >
                <X size={13} />
              </button>
            </div>
          )}
        </div>

        {/* Right Peek Inspector Drawer */}
        {inspectedProxy && (
          <ProxyInspectorDrawer
            proxy={inspectedProxy}
            boundSlots={inspectedSlots}
            isChecking={checkingIds.has(inspectedProxy.id)}
            onClose={() => setInspectedId(null)}
            onCheck={() => runCheckWithTier([inspectedProxy.id], checkTier)}
            onSwapAll={() => openSwapAllPreview(inspectedProxy)}
            onRotate={() => handleRotate(inspectedProxy)}
            onReveal={() => handleReveal(inspectedProxy)}
            onRefresh={onRefresh}
            onToast={onToast}
          />
        )}
      </div>

      {colsMenu && (
        <div
          className="ag-menu"
          style={{ position: 'fixed', left: colsMenu.x, top: colsMenu.y, minWidth: 224 }}
          role="menu"
          onClick={(e) => e.stopPropagation()}
        >
          <div className="ag-menu-header">{t('proxies.visibleColumns')}</div>
          {COLUMN_KEYS.map((key) => (
            <button
              key={key}
              type="button"
              className="ag-menu-item"
              onClick={() => toggleColumn(key)}
            >
              <span>{columnLabel(key, t)}</span>
              <span className={`ag-toggle ${columns[key] ? 'on' : ''}`} />
            </button>
          ))}
        </div>
      )}

      {ctxMenu && (
        <div
          className="ctx-menu"
          style={{ left: ctxMenu.x, top: ctxMenu.y }}
          role="menu"
          onClick={(e) => e.stopPropagation()}
        >
          <button
            type="button"
            className="ctx-item"
            onClick={() => {
              const p = ctxMenu.proxy;
              setCtxMenu(null);
              runCheckWithTier([p.id], 'tier0_liveness');
            }}
          >
            <RefreshCw size={13} /> {t('proxies.ctxQuickPing')}
          </button>
          <button
            type="button"
            className="ctx-item"
            onClick={() => {
              const p = ctxMenu.proxy;
              setCtxMenu(null);
              runCheckWithTier([p.id], 'tier1_intel');
            }}
          >
            <RefreshCw size={13} /> {t('proxies.ctxFullCheck')}
          </button>
          <button
            type="button"
            className="ctx-item"
            onClick={() => {
              const p = ctxMenu.proxy;
              setCtxMenu(null);
              runCheckWithTier([p.id], 'tier2_fraud');
            }}
          >
            <ShieldAlert size={13} /> {t('proxies.ctxPassiveFraud')}
          </button>
          <div className="ctx-sep" />
          <button
            type="button"
            className="ctx-item"
            onClick={() => {
              const p = ctxMenu.proxy;
              setCtxMenu(null);
              navigator.clipboard.writeText(`${p.host}:${p.port}`);
              onToast(t('proxies.toastCopiedAddr', { addr: `${p.host}:${p.port}` }));
            }}
          >
            <Copy size={13} /> {t('proxies.ctxCopyHostPort')}
          </button>
          <button
            type="button"
            className="ctx-item"
            onClick={() => {
              const p = ctxMenu.proxy;
              setCtxMenu(null);
              setInlineTagProxyId(p.id);
              setInlineTagVal('');
            }}
          >
            <Tag size={13} /> {t('proxies.ctxAddTag')}
          </button>
          <button
            type="button"
            className="ctx-item"
            onClick={() => {
              const p = ctxMenu.proxy;
              setCtxMenu(null);
              openSwapAllPreview(p);
            }}
          >
            <ArrowLeftRight size={13} /> {t('proxies.ctxHotSwap')}
          </button>
          {ctxMenu.proxy.has_rotation_url && (
            <button
              type="button"
              className="ctx-item"
              onClick={() => {
                const p = ctxMenu.proxy;
                setCtxMenu(null);
                handleRotate(p);
              }}
            >
              <RotateCw size={13} /> {t('proxies.ctxRotateMobile')}
            </button>
          )}
          <button
            type="button"
            className="ctx-item"
            onClick={() => {
              const p = ctxMenu.proxy;
              setCtxMenu(null);
              handleReveal(p);
            }}
          >
            <Eye size={13} /> {t('proxies.ctxRevealSecret')}
          </button>
          <div className="ctx-sep" />
          <button
            type="button"
            className="ctx-item ctx-danger"
            onClick={async () => {
              const p = ctxMenu.proxy;
              setCtxMenu(null);
              await api.deleteProxy(p.id);
              if (inspectedId === p.id) setInspectedId(null);
              onToast(t('proxies.toastDeletedOne', { label: p.label }));
              onRefresh();
            }}
          >
            <Trash2 size={13} /> {t('proxies.ctxDeleteProxy')}
          </button>
        </div>
      )}

      <ModalDialog
        open={importOpen}
        title={t('proxies.importModalTitle')}
        onClose={() => setImportOpen(false)}
        footer={
          <>
            <button type="button" className="btn" onClick={() => setImportOpen(false)}>
              {t('common.cancel')}
            </button>
            <button
              type="button"
              className="btn btn-primary"
              onClick={handleCommitImport}
              disabled={busy || liveImportParsed.validCount === 0}
            >
              {liveImportParsed.validCount > 0
                ? t('proxies.importSubmitCount', { count: liveImportParsed.validCount })
                : t('proxies.importSubmit')}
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
            <label>{t('proxies.defaultProtocol')}</label>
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
            <label>{t('proxies.proxyType')}</label>
            <select
              className="select"
              value={importKind}
              onChange={(e) => setImportKind(e.target.value as ProxyKind)}
            >
              <option value="static_dc">{t('kind.static_dc')}</option>
              <option value="static_isp">{t('kind.static_isp')}</option>
              <option value="residential">{t('kind.residential')}</option>
              <option value="mobile">{t('kind.mobile')}</option>
            </select>
          </div>
          <div className="field">
            <label>{t('proxies.tagsField')}</label>
            <input
              className="input"
              placeholder="fast-eu, pool-a"
              value={importTags}
              onChange={(e) => setImportTags(e.target.value)}
            />
          </div>
          <div className="field">
            <label>{t('proxies.slotLimitField')}</label>
            <input
              className="input"
              type="number"
              min={1}
              max={100}
              value={importMaxSlots}
              onChange={(e) => setImportMaxSlots(Number(e.target.value) || 1)}
            />
          </div>
        </div>
        <label style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 12.5 }}>
          <input
            type="checkbox"
            checked={importAutoCheck}
            onChange={(e) => setImportAutoCheck(e.target.checked)}
          />
          {t('proxies.autoCheckAfterImport')}
        </label>
      </ModalDialog>

      <ModalDialog
        open={bulkTagOpen}
        title={tp('proxies.bulkTagTitle', selected.size)}
        onClose={() => setBulkTagOpen(false)}
        footer={
          <>
            <button type="button" className="btn" onClick={() => setBulkTagOpen(false)}>
              {t('common.cancel')}
            </button>
            <button type="button" className="btn btn-primary" onClick={handleBulkAddTag}>
              {t('common.apply')}
            </button>
          </>
        }
      >
        <div className="field">
          <label>{t('proxies.bulkTagLabel')}</label>
          <input
            className="input"
            autoFocus
            placeholder="fast-eu, pool-safe"
            value={bulkTagInput}
            onChange={(e) => setBulkTagInput(e.target.value)}
          />
        </div>
      </ModalDialog>

      <ModalDialog
        open={bulkMetaOpen}
        title={tp('proxies.bulkMetaTitle', selected.size)}
        onClose={() => setBulkMetaOpen(false)}
        footer={
          <>
            <button type="button" className="btn" onClick={handleBulkClearExpiry}>
              {t('proxies.clearExpiryBtn')}
            </button>
            <div style={{ flex: 1 }} />
            <button type="button" className="btn" onClick={() => setBulkMetaOpen(false)}>
              {t('common.cancel')}
            </button>
            <button
              type="button"
              className="btn btn-primary"
              disabled={!bulkMetaSlots.trim()}
              onClick={handleBulkMetaApply}
            >
              {t('common.apply')}
            </button>
          </>
        }
      >
        <div className="field">
          <label>{t('proxies.bulkMetaLabel')}</label>
          <input
            className="input mono"
            type="number"
            min={1}
            max={100}
            autoFocus
            placeholder={t('proxies.bulkMetaPlaceholder')}
            value={bulkMetaSlots}
            onChange={(e) => setBulkMetaSlots(e.target.value)}
          />
        </div>
      </ModalDialog>

      <ModalDialog
        open={Boolean(swapModal)}
        title={t('proxies.swapAllTitle', { label: swapModal?.proxy.label ?? '' })}
        onClose={() => setSwapModal(null)}
        footer={
          <>
            <button type="button" className="btn" onClick={() => setSwapModal(null)}>
              {t('common.cancel')}
            </button>
            <button
              type="button"
              className="btn btn-primary"
              disabled={!swapModal || swapModal.plan.length === 0}
              onClick={executeSwapAll}
            >
              {t('proxies.swapAllConfirm')}
            </button>
          </>
        }
      >
        {swapModal && swapModal.plan.length === 0 ? (
          <p className="sec" style={{ margin: 0 }}>
            {t('proxies.swapAllEmpty')}
          </p>
        ) : (
          <div className="surface-card">
            <table className="data-grid">
              <thead>
                <tr>
                  <th>{t('proxies.swapColProject')}</th>
                  <th>{t('proxies.swapColSlot')}</th>
                  <th>{t('proxies.swapColTarget')}</th>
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
                        <span className="pill pill-red">{localizeSwapError(item.error, t)}</span>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </ModalDialog>

      <ModalDialog
        open={Boolean(revealModal)}
        title={t('proxies.revealTitle')}
        onClose={() => setRevealModal(null)}
        footer={
          <button type="button" className="btn btn-primary" onClick={() => setRevealModal(null)}>
            {t('common.close')}
          </button>
        }
      >
        {revealModal && (
          <>
            <div className="pill pill-amber" style={{ alignSelf: 'flex-start' }}>
              <ShieldAlert size={12} /> {t('proxies.revealWarning')}
            </div>
            <pre className="code-block">{revealModal.formatted_url}</pre>
            {revealModal.rotation_url && (
              <div className="field">
                <label>{t('proxies.rotationUrlLabel')}</label>
                <pre className="code-block">{revealModal.rotation_url}</pre>
              </div>
            )}
            <button
              type="button"
              className="btn"
              style={{ alignSelf: 'flex-start' }}
              onClick={() => {
                navigator.clipboard.writeText(revealModal.formatted_url);
                onToast(t('common.copied'));
              }}
            >
              <Copy size={13} /> {t('common.copyUrl')}
            </button>
          </>
        )}
      </ModalDialog>

      <ModalDialog
        open={confirmDeleteIds.length > 0}
        title={tp('proxies.deleteConfirmTitle', confirmDeleteIds.length)}
        onClose={() => setConfirmDeleteIds([])}
        footer={
          <>
            <button type="button" className="btn" onClick={() => setConfirmDeleteIds([])}>
              {t('common.cancel')}
            </button>
            <button
              type="button"
              className="btn btn-danger"
              onClick={() => handleBulkDeleteIds(confirmDeleteIds)}
            >
              <Trash2 size={13} /> {t('proxies.deleteConfirmBtn', { count: confirmDeleteIds.length })}
            </button>
          </>
        }
      >
        <p className="sec" style={{ margin: 0, fontSize: 12.5 }}>
          {t('proxies.deleteConfirmBody')}
        </p>
      </ModalDialog>

      <ModalDialog
        open={shortcutsOpen}
        title={t('proxies.shortcutsModalTitle')}
        onClose={() => setShortcutsOpen(false)}
        footer={
          <button type="button" className="btn btn-primary" onClick={() => setShortcutsOpen(false)}>
            {t('common.gotIt')}
          </button>
        }
      >
        <div className="shortcut-list">
          <div className="shortcut-row">
            <span className="sec">{t('proxies.scSearch')}</span>
            <span className="shortcut-keys">
              <kbd className="kbd">Ctrl</kbd>
              <kbd className="kbd">F</kbd>
              <span className="muted">/</span>
              <kbd className="kbd">/</kbd>
            </span>
          </div>
          <div className="shortcut-row">
            <span className="sec">{t('proxies.scSelectAll')}</span>
            <span className="shortcut-keys">
              <kbd className="kbd">Ctrl</kbd>
              <kbd className="kbd">A</kbd>
            </span>
          </div>
          <div className="shortcut-row">
            <span className="sec">{t('proxies.scDragSelect')}</span>
            <span className="shortcut-keys">
              <kbd className="kbd">{t('proxies.scDragHold')}</kbd>
              <span className="muted">{t('proxies.scOr')}</span>
              <kbd className="kbd">Shift</kbd>
            </span>
          </div>
          <div className="shortcut-row">
            <span className="sec">{t('proxies.scCopy')}</span>
            <span className="shortcut-keys">
              <kbd className="kbd">Ctrl</kbd>
              <kbd className="kbd">C</kbd>
            </span>
          </div>
          <div className="shortcut-row">
            <span className="sec">{t('proxies.scNavigate')}</span>
            <span className="shortcut-keys">
              <kbd className="kbd">↑</kbd>
              <kbd className="kbd">↓</kbd>
              <span className="muted">/</span>
              <kbd className="kbd">J</kbd>
              <kbd className="kbd">K</kbd>
            </span>
          </div>
          <div className="shortcut-row">
            <span className="sec">{t('proxies.scToggleRow')}</span>
            <span className="shortcut-keys">
              <kbd className="kbd">Space</kbd>
            </span>
          </div>
          <div className="shortcut-row">
            <span className="sec">{t('proxies.scCheckSelected')}</span>
            <span className="shortcut-keys">
              <kbd className="kbd">R</kbd>
            </span>
          </div>
          <div className="shortcut-row">
            <span className="sec">{t('proxies.scAddTag')}</span>
            <span className="shortcut-keys">
              <kbd className="kbd">T</kbd>
            </span>
          </div>
          <div className="shortcut-row">
            <span className="sec">{t('proxies.scImport')}</span>
            <span className="shortcut-keys">
              <kbd className="kbd">I</kbd>
            </span>
          </div>
          <div className="shortcut-row">
            <span className="sec">{t('proxies.scDeleteSelected')}</span>
            <span className="shortcut-keys">
              <kbd className="kbd">Del</kbd>
            </span>
          </div>
          <div className="shortcut-row">
            <span className="sec">{t('proxies.scSwitchTabs')}</span>
            <span className="shortcut-keys">
              <kbd className="kbd">Alt</kbd>
              <kbd className="kbd">1..6</kbd>
            </span>
          </div>
          <div className="shortcut-row">
            <span className="sec">{t('proxies.scDismiss')}</span>
            <span className="shortcut-keys">
              <kbd className="kbd">Esc</kbd>
            </span>
          </div>
        </div>
      </ModalDialog>
    </>
  );
}

function SortTh({
  label,
  sortKey,
  active,
  onSort,
}: {
  label: string;
  sortKey: SortKey;
  active: { key: SortKey; dir: SortDir } | null;
  onSort: (k: SortKey) => void;
}) {
  const isMe = active?.key === sortKey;
  return (
    <th>
      <button
        type="button"
        className={`sort-th-btn ${isMe ? 'sort-active' : ''}`}
        onClick={() => onSort(sortKey)}
      >
        <span>{label}</span>
        {isMe && (active.dir === 'asc' ? <ArrowUp size={11} /> : <ArrowDown size={11} />)}
      </button>
    </th>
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
  const { locale, t } = useI18n();
  const [label, setLabel] = useState(proxy.label);
  const [tags, setTags] = useState(proxy.tags.join(', '));
  const [maxSlots, setMaxSlots] = useState(proxy.max_slots);
  const [status, setStatus] = useState<ProxyStatus>(proxy.status);
  const [expires, setExpires] = useState(proxy.expires_at ? proxy.expires_at.slice(0, 16) : '');
  const [rotUrl, setRotUrl] = useState('');
  const [banDomain, setBanDomain] = useState('');
  const [banTtl, setBanTtl] = useState('30');
  const [p0fChoice, setP0fChoice] = useState(proxy.provider_meta?.p0f_signature ?? 'win11');
  const [shardxBusy, setShardxBusy] = useState(false);

  useEffect(() => {
    setLabel(proxy.label);
    setTags(proxy.tags.join(', '));
    setMaxSlots(proxy.max_slots);
    setStatus(proxy.status);
    setExpires(proxy.expires_at ? proxy.expires_at.slice(0, 16) : '');
    setRotUrl('');
    setP0fChoice(proxy.provider_meta?.p0f_signature ?? 'win11');
  }, [proxy]);

  const clearExpiryNow = async () => {
    setExpires('');
    try {
      await api.patchProxy(proxy.id, { expires_at: null });
      onToast(t('proxies.toastExpiryClearedOne'));
      onRefresh();
    } catch (e) {
      onToast(t('common.error', { message: localizeApiError(e, t) }));
    }
  };

  const handleShardXDelNp = async () => {
    setShardxBusy(true);
    const nextVal = !Boolean(proxy.provider_meta?.del_np);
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

  const saveEdit = async () => {
    try {
      const patch: Record<string, unknown> = {
        label,
        max_slots: maxSlots,
        status,
        tags: tags
          .split(/[,\s]+/)
          .map((tag) => tag.trim())
          .filter(Boolean),
        expires_at: expires ? new Date(expires).toISOString() : null,
      };
      if (rotUrl.trim()) patch.rotation_url = rotUrl.trim();
      await api.patchProxy(proxy.id, patch);
      onToast(t('common.saved'));
      onRefresh();
    } catch (e) {
      onToast(t('common.error', { message: localizeApiError(e, t) }));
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
      onToast(t('proxies.toastDomainBanned', { domain: banDomain.trim(), label: proxy.label }));
      setBanDomain('');
      onRefresh();
    } catch (e) {
      onToast(t('common.error', { message: localizeApiError(e, t) }));
    }
  };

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

        {proxy.provider_meta?.provider_kind === 'shardx' && proxy.provider_meta.order_id != null && (
          <div className="insp-section">
            <div className="insp-title">
              <span className="row-flex" style={{ gap: 6 }}>
                <ShardXIcon size={13} /> {t('inspector.secShardX')}
              </span>
              <span className="mono muted">#{proxy.provider_meta.order_id}</span>
            </div>
            <div className="kv-grid">
              <div className="kv-item">
                <span className="kv-label">{t('inspector.lblProduct')}</span>
                <span className="kv-val">{proxy.provider_meta.product_name ?? 'DC / ISP'}</span>
              </div>
              <div className="kv-item">
                <span className="kv-label">{t('inspector.lblAutoRenewal')}</span>
                <span className="kv-val">
                  {proxy.provider_meta.del_np ? (
                    <span className="pill pill-red">{t('inspector.delNpBadge')}</span>
                  ) : proxy.provider_meta.auto_renewal ? (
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
                <span className="kv-val mono">
                  {proxy.provider_meta.p0f_signature ?? t('inspector.p0fDefault')}
                </span>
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
              className={`btn btn-xs ${proxy.provider_meta.del_np ? '' : 'btn-danger'}`}
              style={{ width: '100%', justifyContent: 'center' }}
              disabled={shardxBusy}
              onClick={handleShardXDelNp}
            >
              {proxy.provider_meta.del_np
                ? t('inspector.delNpCancelBtn')
                : t('inspector.delNpMarkBtn')}
            </button>
          </div>
        )}

        <div className="insp-section">
          <div className="insp-title">
            <span>{t('inspector.secSlots')}</span>
            <span className="mono">
              {boundSlots.length}/{proxy.max_slots}
            </span>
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
                      {s.project_slug} · {s.external_identity_id}
                    </div>
                  </div>
                  <button
                    type="button"
                    className="btn btn-xs"
                    onClick={() => {
                      navigator.clipboard.writeText(s.http_proxy_url);
                      onToast(t('proxies.toastCopiedSlotUrl'));
                    }}
                  >
                    <Copy size={11} /> {t('inspector.btnUrl')}
                  </button>
                </div>
              ))}
            </div>
          )}
        </div>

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
                        onToast(t('proxies.toastDomainUnbanned', { domain: d.domain_key }));
                        onRefresh();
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
                <option value="active">{t('status.active')}</option>
                <option value="degraded">{t('status.degraded')}</option>
                <option value="draining">{t('status.draining')}</option>
                <option value="disabled">{t('status.disabled')}</option>
                <option value="payment_required">{t('status.payment_required')}</option>
                <option value="expired">{t('status.expired')}</option>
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
              placeholder={
                proxy.has_rotation_url ? t('inspector.rotUrlSetPlaceholder') : 'https://...'
              }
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
                onToast(t('proxies.toastDeletedOne', { label: proxy.label }));
                onClose();
                onRefresh();
              }}
            >
              <Trash2 size={12} /> {t('common.delete')}
            </button>
            <button type="button" className="btn btn-xs btn-primary" onClick={saveEdit}>
              {t('common.save')}
            </button>
          </div>
        </div>
      </div>
    </aside>
  );
}

function getEffectivePing(p: ProxyView, live?: CheckProgressEvent): number | null {
  return live?.connect_ms ?? live?.ping_ms ?? p.intel?.connect_ms ?? p.intel?.ping_ms ?? null;
}

function computeAvgPing(
  items: ProxyView[],
  liveProgress: Record<string, CheckProgressEvent>
): number | null {
  let sum = 0;
  let cnt = 0;
  for (const p of items) {
    const ms = getEffectivePing(p, liveProgress[p.id]);
    if (ms != null) {
      sum += ms;
      cnt++;
    }
  }
  return cnt > 0 ? Math.round(sum / cnt) : null;
}

function pingColor(ms: number): string {
  if (ms < 180) return 'var(--green)';
  if (ms <= 250) return 'var(--text)';
  if (ms <= 450) return 'var(--amber)';
  return 'var(--red)';
}

function formatPingTooltip(
  p: ProxyView,
  live: CheckProgressEvent | undefined,
  locale: Locale,
  t: TranslateFn
): string {
  const parts: string[] = [];
  const conn = live?.connect_ms ?? p.intel?.connect_ms;
  const http = live?.ping_ms ?? p.intel?.ping_ms;
  if (conn != null) parts.push(t('proxies.pingTooltipConnect', { ms: conn }));
  if (http != null) parts.push(t('proxies.pingTooltipHttps', { ms: http }));
  if (p.intel?.checked_at) {
    parts.push(t('proxies.pingTooltipChecked', { time: formatTime(p.intel.checked_at, locale) }));
  }
  parts.push(t('proxies.pingTooltipClick'));
  return parts.join(' · ');
}

function formatIpTypeShort(t: string | null | undefined): string | null {
  if (!t) return null;
  const l = t.toLowerCase();
  if (l === 'isp') return 'ISP';
  if (l === 'hosting' || l === 'datacenter') return 'DC';
  if (l === 'mobile') return 'MOB';
  return null;
}

function ipTypeLabel(raw: string, t: TranslateFn): string {
  switch (raw.toLowerCase()) {
    case 'isp':
      return t('ipType.isp');
    case 'hosting':
      return t('ipType.hosting');
    case 'datacenter':
      return t('ipType.datacenter');
    case 'mobile':
      return t('ipType.mobile');
    default:
      return t('ipType.unknown');
  }
}

function kindLabel(kind: ProxyKind, t: TranslateFn): string {
  switch (kind) {
    case 'static_dc':
      return t('kind.static_dc');
    case 'static_isp':
      return t('kind.static_isp');
    case 'residential':
      return t('kind.residential');
    case 'mobile':
      return t('kind.mobile');
  }
}

function statusLabel(status: ProxyStatus, t: TranslateFn): string {
  switch (status) {
    case 'active':
      return t('status.active');
    case 'degraded':
      return t('status.degraded');
    case 'draining':
      return t('status.draining');
    case 'disabled':
      return t('status.disabled');
    case 'expired':
      return t('status.expired');
    case 'payment_required':
      return t('status.payment_required');
  }
}

function isExpiringSoon(iso: string): boolean {
  const hrs = (new Date(iso).getTime() - Date.now()) / 3600_000;
  return hrs >= 0 && hrs <= 72;
}

function groupLabel(g: GroupByKey, t: TranslateFn): string {
  switch (g) {
    case 'none':
      return t('proxies.group.none');
    case 'country':
      return t('proxies.group.country');
    case 'asn':
      return t('proxies.group.asn');
    case 'status':
      return t('proxies.group.status');
    case 'tag':
      return t('proxies.group.tag');
  }
}

function sortLabel(s: { key: SortKey; dir: SortDir } | null, t: TranslateFn): string {
  if (!s) return t('common.defaultShort');
  const arrow = s.dir === 'asc' ? '↑' : '↓';
  switch (s.key) {
    case 'proxy':
      return t('proxies.sortShort.proxy', { arrow });
    case 'geo':
      return t('proxies.sortShort.geo', { arrow });
    case 'latency':
      return t('proxies.sortShort.latency', { arrow });
    case 'purity':
      return t('proxies.sortShort.purity', { arrow });
    case 'slots':
      return t('proxies.sortShort.slots', { arrow });
    case 'expires':
      return t('proxies.sortShort.expires', { arrow });
  }
}

function formatDomainPillTooltip(
  d: ProxyView['domain_health'][number],
  locale: Locale,
  t: TranslateFn
): string {
  const stats = `403: ${d.l7_403_1h}, 429: ${d.l7_429_1h}, L4: ${d.l4_errors_1h}, 200: ${d.l7_200_1h}`;
  if (d.state === 'banned') {
    const until = d.banned_until
      ? t('proxies.domainTooltipBannedUntil', { time: formatTime(d.banned_until, locale) })
      : '';
    return t('proxies.domainTooltipBanned', { domain: d.domain_key, until, stats });
  }
  if (d.state === 'half_open') {
    return t('proxies.domainTooltipHalfOpen', { domain: d.domain_key, stats });
  }
  if (d.state === 'degraded') {
    return t('proxies.domainTooltipDegraded', { domain: d.domain_key, stats });
  }
  return t('proxies.domainTooltipHealthy', { domain: d.domain_key, stats });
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

function StatusDot({ status, t }: { status: ProxyStatus; t: TranslateFn }) {
  const cls =
    status === 'active'
      ? 'dot-green'
      : status === 'degraded' || status === 'draining'
      ? 'dot-amber'
      : status === 'payment_required' || status === 'expired'
      ? 'dot-red'
      : 'dot-muted';
  return <span className={`dot ${cls}`} title={statusLabel(status, t)} />;
}
