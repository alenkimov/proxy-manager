import { useDeferredValue, useEffect, useMemo, useRef, useState, type MouseEvent } from 'react';
import { api } from '../api';
import { localizeApiError } from '../i18n/backend';
import { useI18n } from '../i18n/context';
import type {
  CheckProgressEvent,
  CheckTier,
  ProxyKind,
  ProxyProtocol,
  ProxyView,
  RevealedProxySecret,
  SlotView,
  SwapPreviewItem,
} from '../types';
import { parseBulkLinesLive } from '../utils/proxyParser';
import { buildProxySlotMap, getProxySlotOccupancy } from '../utils/slotOccupancy';
import { ProxiesBulkDock, ProxiesContextMenu } from './ProxiesBulkDock';
import { ProxiesCommandBar } from './ProxiesCommandBar';
import {
  BulkMetaModal,
  BulkTagModal,
  ConfirmDeleteModal,
  ImportProxiesModal,
  RevealSecretModal,
  ShortcutsModal,
  SwapAllModal,
} from './ProxiesModals';
import { ColumnToggleMenu, ProxiesTable } from './ProxiesTable';
import { ProxyInspectorDrawer } from './ProxyInspectorDrawer';
import {
  computeFooterStats,
  DEFAULT_COLUMNS,
  filterAndSortProxies,
  groupProxies,
  parseTagList,
  readStoredGroupBy,
  readStoredJson,
  tierShortLabel,
  writeStoredGroupBy,
  writeStoredJson,
  type ColumnKey,
  type GroupByKey,
  type SortKey,
  type SortState,
  type StatusFilter,
} from './proxyViewModel';
import { useProxiesKeyboard } from './useProxiesKeyboard';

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

function useSelectionState(filteredAndSorted: ProxyView[]) {
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const lastClickIndexRef = useRef<number | null>(null);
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

  const handleCheckboxMouseDown = (e: MouseEvent, idx: number, id: string) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();

    if (e.shiftKey && lastClickIndexRef.current !== null) {
      const anchor = lastClickIndexRef.current;
      const [start, end] = idx > anchor ? [anchor, idx] : [idx, anchor];
      setSelected((prev) => {
        const next = new Set(prev);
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
    const next = new Set(baseSelected);
    if (mode === 'select') next.add(id);
    else next.delete(id);
    setSelected(next);
  };

  const handleRowMouseEnter = (idx: number) => {
    const drag = dragSelectRef.current;
    if (!drag) return;
    const [start, end] = idx >= drag.startIdx ? [drag.startIdx, idx] : [idx, drag.startIdx];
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

  return {
    selected,
    setSelected,
    isDragSelecting,
    handleCheckboxMouseDown,
    handleRowMouseEnter,
    toggleAllVisible,
    toggleGroupSelection,
  };
}

function useProxyMutations({
  proxies,
  liveProgress,
  inspectedId,
  setInspectedId,
  setSelected,
  onRefresh,
  onToast,
}: {
  proxies: ProxyView[];
  liveProgress: Record<string, CheckProgressEvent>;
  inspectedId: string | null;
  setInspectedId: (id: string | null) => void;
  setSelected: React.Dispatch<React.SetStateAction<Set<string>>>;
  onRefresh: () => void;
  onToast: (msg: string) => void;
}) {
  const { t, tp } = useI18n();
  const [checkTier, setCheckTier] = useState<CheckTier>('tier1_intel');
  const [probeDomains, setProbeDomains] = useState('');
  const [checkingIds, setCheckingIds] = useState<Set<string>>(new Set());
  const [refreshingFeeds, setRefreshingFeeds] = useState(false);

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
    setCheckingIds((prev) => new Set([...prev, ...ids]));
    setTimeout(() => {
      setCheckingIds((prev) => {
        let changed = false;
        const next = new Set(prev);
        for (const id of ids) if (next.delete(id)) changed = true;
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
      const domains = tier === 'tier3_domains' ? parseTagList(probeDomains, false) : [];
      const res = await api.checkProxies(notBusy, tier, domains);
      if (res.total === 0) {
        onToast(t('proxies.toastCheckInProgress'));
      } else if (res.skipped_in_flight > 0) {
        onToast(t('proxies.toastCheckStartedSkipped', { total: res.total, skipped: res.skipped_in_flight }));
      } else if (tier !== 'tier0_liveness' || res.total > 1) {
        onToast(t('proxies.toastCheckStarted', { total: res.total, tier: tierShortLabel(tier) }));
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
      onToast(t('proxies.toastFeedsLoaded', { ipsum: f.ipsum_entries, dc: f.datacenter_cidrs, vpn: f.vpn_cidrs }));
      onRefresh();
    } catch (e) {
      onToast(t('proxies.toastFeedsError', { message: localizeApiError(e, t) }));
    } finally {
      setRefreshingFeeds(false);
    }
  };

  const handleDeleteIds = async (ids: string[]) => {
    if (ids.length === 0) return;
    let deleted = 0;
    try {
      for (const id of ids) {
        await api.deleteProxy(id);
        deleted++;
      }
      const idSet = new Set(ids);
      if (inspectedId && idSet.has(inspectedId)) setInspectedId(null);
      setSelected((prev) => {
        const next = new Set(prev);
        ids.forEach((id) => next.delete(id));
        return next;
      });
      onToast(
        ids.length === 1
          ? t('proxies.toastDeletedOne', { label: proxies.find((p) => p.id === ids[0])?.label ?? ids[0] })
          : tp('proxies.toastDeletedCount', ids.length)
      );
    } catch (e) {
      onToast(t('common.error', { message: localizeApiError(e, t) }));
    } finally {
      if (deleted > 0) onRefresh();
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

  return {
    checkTier,
    setCheckTier,
    probeDomains,
    setProbeDomains,
    checkingIds,
    refreshingFeeds,
    runCheckWithTier,
    handleRefreshFeedsNow,
    handleDeleteIds,
    handleRotate,
  };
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
  const [statusFilter, setStatusFilter] = useState<StatusFilter>('all');
  const [countryFilter, setCountryFilter] = useState<string | null>(null);
  const [asnFilter, setAsnFilter] = useState<string | null>(null);
  const [inspectedId, setInspectedId] = useState<string | null>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);

  const [sortState, setSortState] = useState<SortState>(() => readStoredJson<SortState>('pm_sort_v1', null));
  const [groupBy, setGroupBy] = useState<GroupByKey>(readStoredGroupBy);
  const [collapsedGroups, setCollapsedGroups] = useState<Set<string>>(new Set());
  const [columns, setColumns] = useState<Record<ColumnKey, boolean>>(() => ({
    ...DEFAULT_COLUMNS,
    ...readStoredJson<Partial<Record<ColumnKey, boolean>>>('pm_visible_cols_v2', {}),
  }));

  const [colsMenu, setColsMenu] = useState<{ x: number; y: number } | null>(null);
  const [viewMenuOpen, setViewMenuOpen] = useState(false);
  const [viewSubmenu, setViewSubmenu] = useState<'group' | 'sort' | 'cols' | null>(null);
  const [dockCheckOpen, setDockCheckOpen] = useState(false);
  const [ctxMenu, setCtxMenu] = useState<{ x: number; y: number; proxy: ProxyView } | null>(null);
  const [inlineTagProxyId, setInlineTagProxyId] = useState<string | null>(null);
  const [inlineTagVal, setInlineTagVal] = useState('');

  const [importOpen, setImportOpen] = useState(false);
  const [importRaw, setImportRaw] = useState('');
  const [importProto, setImportProto] = useState<ProxyProtocol>('http');
  const [importKind, setImportKind] = useState<ProxyKind>('static_dc');
  const [importTags, setImportTags] = useState('');
  const [importMaxSlots, setImportMaxSlots] = useState(4);
  const [importAutoCheck, setImportAutoCheck] = useState(true);
  const [busy, setBusy] = useState(false);

  const [swapModal, setSwapModal] = useState<{ proxy: ProxyView; plan: SwapPreviewItem[] } | null>(null);
  const [revealModal, setRevealModal] = useState<RevealedProxySecret | null>(null);
  const [bulkTagOpen, setBulkTagOpen] = useState(false);
  const [bulkTagInput, setBulkTagInput] = useState('');
  const [bulkMetaOpen, setBulkMetaOpen] = useState(false);
  const [bulkMetaSlots, setBulkMetaSlots] = useState('');
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [confirmDeleteIds, setConfirmDeleteIds] = useState<string[]>([]);

  const deferredImportRaw = useDeferredValue(importRaw);
  const liveImportParsed = useMemo(
    () => parseBulkLinesLive(deferredImportRaw, importProto, proxies),
    [deferredImportRaw, importProto, proxies]
  );
  const slotsByProxy = useMemo(() => buildProxySlotMap(slots), [slots]);
  const filteredAndSorted = useMemo(
    () =>
      filterAndSortProxies(proxies, {
        search,
        statusFilter,
        activeTag,
        countryFilter,
        asnFilter,
        sortState,
        liveProgress,
        slotOccupancy: getProxySlotOccupancy,
      }),
    [proxies, search, statusFilter, activeTag, countryFilter, asnFilter, sortState, liveProgress]
  );
  const groupedSections = useMemo(
    () => groupProxies(filteredAndSorted, groupBy, locale, t),
    [filteredAndSorted, groupBy, locale, t]
  );
  const footerStats = useMemo(() => computeFooterStats(filteredAndSorted, liveProgress), [filteredAndSorted, liveProgress]);
  const flatRowIndexMap = useMemo(
    () => new Map(filteredAndSorted.map((p, idx) => [p.id, idx])),
    [filteredAndSorted]
  );
  const inspectedProxy = inspectedId ? proxies.find((p) => p.id === inspectedId) ?? null : null;
  const inspectedSlots = inspectedProxy ? slotsByProxy.get(inspectedProxy.id) ?? [] : [];
  const hasAnyProviderProxy = useMemo(() => proxies.some((p) => p.provider_meta?.provider_kind != null), [proxies]);

  const sel = useSelectionState(filteredAndSorted);
  const mut = useProxyMutations({
    proxies,
    liveProgress,
    inspectedId,
    setInspectedId,
    setSelected: sel.setSelected,
    onRefresh,
    onToast,
  });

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
    return () => window.removeEventListener('click', close);
  }, [ctxMenu, colsMenu, viewMenuOpen, dockCheckOpen]);

  const copyText = (text: string, okToast: string) => {
    navigator.clipboard.writeText(text).then(
      () => onToast(okToast),
      () => onToast(t('common.clipboardFailed'))
    );
  };

  const toggleSort = (key: SortKey) => {
    setSortState((prev) => {
      const next: SortState = !prev || prev.key !== key ? { key, dir: 'asc' } : prev.dir === 'asc' ? { key, dir: 'desc' } : null;
      writeStoredJson('pm_sort_v1', next);
      return next;
    });
  };

  const toggleColumn = (key: ColumnKey) => {
    setColumns((prev) => {
      const next = { ...prev, [key]: !prev[key] };
      writeStoredJson('pm_visible_cols_v2', next);
      return next;
    });
  };

  const commitInlineTag = async (proxy: ProxyView) => {
    const clean = parseTagList(inlineTagVal);
    setInlineTagProxyId(null);
    setInlineTagVal('');
    if (clean.length === 0) return;
    try {
      await api.patchProxy(proxy.id, { tags: Array.from(new Set([...proxy.tags, ...clean])) });
      onToast(t('proxies.toastTagAdded', { label: proxy.label }));
      onRefresh();
    } catch (e) {
      onToast(t('common.error', { message: localizeApiError(e, t) }));
    }
  };

  const handleBulkAddTag = async () => {
    const newTags = parseTagList(bulkTagInput);
    if (newTags.length === 0) return;
    const ids = Array.from(sel.selected);
    let updated = 0;
    try {
      for (const id of ids) {
        const prx = proxies.find((p) => p.id === id);
        if (prx) {
          await api.patchProxy(id, { tags: Array.from(new Set([...prx.tags, ...newTags])) });
          updated++;
        }
      }
      setBulkTagOpen(false);
      setBulkTagInput('');
      onToast(tp('proxies.toastTagsAddedCount', ids.length));
    } catch (e) {
      onToast(t('common.error', { message: localizeApiError(e, t) }));
    } finally {
      if (updated > 0) onRefresh();
    }
  };

  const handleBulkMetaApply = async () => {
    const ids = Array.from(sel.selected);
    const maxS = parseInt(bulkMetaSlots, 10);
    if (!Number.isFinite(maxS) || maxS < 1) return;
    let updated = 0;
    try {
      for (const id of ids) {
        await api.patchProxy(id, { max_slots: maxS });
        updated++;
      }
      setBulkMetaOpen(false);
      setBulkMetaSlots('');
      onToast(t('proxies.toastSlotLimitUpdated', { count: ids.length }));
    } catch (e) {
      onToast(t('common.error', { message: localizeApiError(e, t) }));
    } finally {
      if (updated > 0) onRefresh();
    }
  };

  const handleBulkClearExpiry = async () => {
    const ids = Array.from(sel.selected);
    let updated = 0;
    try {
      for (const id of ids) {
        await api.patchProxy(id, { expires_at: null });
        updated++;
      }
      setBulkMetaOpen(false);
      onToast(tp('proxies.toastExpiryCleared', ids.length));
    } catch (e) {
      onToast(t('common.error', { message: localizeApiError(e, t) }));
    } finally {
      if (updated > 0) onRefresh();
    }
  };

  const handleCommitImport = async () => {
    setBusy(true);
    try {
      const res = await api.importProxies({
        raw: importRaw,
        default_protocol: importProto,
        default_kind: importKind,
        default_tags: parseTagList(importTags, false),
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

  const handleReveal = async (proxy: ProxyView) => {
    try {
      setRevealModal(await api.revealProxy(proxy.id));
    } catch (e) {
      onToast(t('common.error', { message: localizeApiError(e, t) }));
    }
  };

  const anyModalOpen =
    importOpen || bulkTagOpen || bulkMetaOpen || Boolean(swapModal) || Boolean(revealModal) || shortcutsOpen || confirmDeleteIds.length > 0;

  useProxiesKeyboard({
    anyModalOpen,
    search,
    setSearch,
    searchInputRef,
    filteredAndSorted,
    selected: sel.selected,
    setSelected: sel.setSelected,
    inspectedId,
    setInspectedId,
    inspectedProxy,
    flatRowIndexMap,
    checkTier: mut.checkTier,
    runCheckWithTier: mut.runCheckWithTier,
    setImportOpen,
    setBulkTagOpen,
    setInlineTagProxyId,
    setInlineTagVal,
    setConfirmDeleteIds,
    setShortcutsOpen,
    dismissMenus: () => {
      if (ctxMenu) { setCtxMenu(null); return true; }
      if (colsMenu) { setColsMenu(null); return true; }
      if (viewMenuOpen) { setViewMenuOpen(false); setViewSubmenu(null); return true; }
      if (dockCheckOpen) { setDockCheckOpen(false); return true; }
      return false;
    },
    onCopyText: copyText,
    t,
    tp,
    onToast,
  });

  return (
    <>
      <ProxiesCommandBar
        totalCount={proxies.length}
        activeTag={activeTag}
        onClearTag={onClearTag}
        countryFilter={countryFilter}
        onClearCountry={() => setCountryFilter(null)}
        asnFilter={asnFilter}
        onClearAsn={() => setAsnFilter(null)}
        statusFilter={statusFilter}
        onStatusFilter={setStatusFilter}
        search={search}
        onSearch={setSearch}
        searchInputRef={searchInputRef}
        groupBy={groupBy}
        onChangeGroupBy={(g) => {
          setGroupBy(g);
          setCollapsedGroups(new Set());
          writeStoredGroupBy(g);
        }}
        sortState={sortState}
        onResetSort={() => {
          setSortState(null);
          writeStoredJson('pm_sort_v1', null);
        }}
        onToggleSort={toggleSort}
        columns={columns}
        onToggleColumn={toggleColumn}
        viewMenuOpen={viewMenuOpen}
        setViewMenuOpen={setViewMenuOpen}
        viewSubmenu={viewSubmenu}
        setViewSubmenu={setViewSubmenu}
        onCloseOtherMenus={() => {
          setColsMenu(null);
          setCtxMenu(null);
        }}
        onOpenImport={() => setImportOpen(true)}
      />

      {checkBanner && checkBanner.total > 0 && (
        <div
          className="thin-progress"
          title={t('proxies.checkProgressTitle', { completed: checkBanner.completed, total: checkBanner.total })}
        >
          <div className="thin-progress-fill" style={{ width: `${(checkBanner.completed / checkBanner.total) * 100}%` }} />
        </div>
      )}

      <div className="split-body">
        <div className={`table-pane ${sel.isDragSelecting ? 'is-drag-selecting' : ''}`}>
          <div tabIndex={0} role="region" aria-label={t('proxies.tableAria')} className="grid-scroll">
            <ProxiesTable
              totalProxies={proxies.length}
              filteredCount={filteredAndSorted.length}
              groupedSections={groupedSections}
              groupBy={groupBy}
              collapsedGroups={collapsedGroups}
              onToggleCollapseGroup={(key) =>
                setCollapsedGroups((prev) => {
                  const next = new Set(prev);
                  if (next.has(key)) next.delete(key);
                  else next.add(key);
                  return next;
                })
              }
              columns={columns}
              visibleColCount={3 + Object.values(columns).filter(Boolean).length}
              sortState={sortState}
              onToggleSort={toggleSort}
              selected={sel.selected}
              onToggleAllVisible={sel.toggleAllVisible}
              onToggleGroupSelection={sel.toggleGroupSelection}
              colsMenuOpen={Boolean(colsMenu)}
              onOpenColsMenu={(pos) => {
                setCtxMenu(null);
                setViewMenuOpen(false);
                setColsMenu(pos);
              }}
              onOpenImport={() => setImportOpen(true)}
              flatRowIndexMap={flatRowIndexMap}
              liveProgress={liveProgress}
              slotsByProxy={slotsByProxy}
              checkingIds={mut.checkingIds}
              feedsLoaded={feedsLoaded}
              hasAnyProviderProxy={hasAnyProviderProxy}
              inspectedId={inspectedId}
              refreshingFeeds={mut.refreshingFeeds}
              countryFilter={countryFilter}
              asnFilter={asnFilter}
              inlineTagProxyId={inlineTagProxyId}
              inlineTagVal={inlineTagVal}
              checkTier={mut.checkTier}
              onSetCountryFilter={setCountryFilter}
              onSetAsnFilter={setAsnFilter}
              onSetInlineTagProxyId={setInlineTagProxyId}
              onSetInlineTagVal={setInlineTagVal}
              onCommitInlineTag={commitInlineTag}
              onCheckboxMouseDown={sel.handleCheckboxMouseDown}
              onRowMouseEnter={sel.handleRowMouseEnter}
              onToggleInspect={(id, cur) => setInspectedId(cur ? null : id)}
              onRowContextMenu={(e, p) => {
                e.preventDefault();
                setCtxMenu({
                  x: Math.max(8, Math.min(e.clientX, window.innerWidth - 210)),
                  y: Math.max(8, Math.min(e.clientY, window.innerHeight - 290)),
                  proxy: p,
                });
              }}
              onRunCheck={mut.runCheckWithTier}
              onRefreshFeeds={mut.handleRefreshFeedsNow}
              onOpenSwapAll={openSwapAllPreview}
            />
          </div>

          <footer className="table-footer mono">
            <span>{t('proxies.footerShown', { shown: filteredAndSorted.length, total: proxies.length })}</span>
            {footerStats.avgPing != null && <span>{t('proxies.avgPing', { ms: footerStats.avgPing })}</span>}
            <span>{tp('proxies.footerCountries', footerStats.countries)}</span>
            <span>{t('proxies.footerAsns', { count: footerStats.asns })}</span>
            {!feedsLoaded && (
              <button
                type="button"
                className="footer-link-btn"
                onClick={mut.handleRefreshFeedsNow}
                disabled={mut.refreshingFeeds}
              >
                {mut.refreshingFeeds ? t('proxies.footerDownloadingFeeds') : t('proxies.footerDownloadFeeds')}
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

          {sel.selected.size > 0 && (
            <ProxiesBulkDock
              selected={sel.selected}
              checkingIds={mut.checkingIds}
              checkTier={mut.checkTier}
              setCheckTier={mut.setCheckTier}
              probeDomains={mut.probeDomains}
              setProbeDomains={mut.setProbeDomains}
              dockCheckOpen={dockCheckOpen}
              setDockCheckOpen={setDockCheckOpen}
              onRunCheck={mut.runCheckWithTier}
              onOpenBulkTag={() => setBulkTagOpen(true)}
              onOpenBulkMeta={() => setBulkMetaOpen(true)}
              onExport={() => {
                const lines = proxies
                  .filter((p) => sel.selected.has(p.id))
                  .map((p) => `${p.protocol}://${p.host}:${p.port}`);
                copyText(lines.join('\n'), tp('proxies.toastExportedCount', lines.length));
              }}
              onDelete={() => mut.handleDeleteIds(Array.from(sel.selected))}
              onClear={() => sel.setSelected(new Set())}
            />
          )}
        </div>

        {inspectedProxy && (
          <ProxyInspectorDrawer
            proxy={inspectedProxy}
            boundSlots={inspectedSlots}
            isChecking={mut.checkingIds.has(inspectedProxy.id)}
            onClose={() => setInspectedId(null)}
            onCheck={() => mut.runCheckWithTier([inspectedProxy.id], mut.checkTier)}
            onSwapAll={() => openSwapAllPreview(inspectedProxy)}
            onRotate={() => mut.handleRotate(inspectedProxy)}
            onReveal={() => handleReveal(inspectedProxy)}
            onRefresh={onRefresh}
            onToast={onToast}
          />
        )}
      </div>

      {colsMenu && (
        <ColumnToggleMenu
          columns={columns}
          onToggle={toggleColumn}
          className="ag-menu"
          style={{ position: 'fixed', left: colsMenu.x, top: colsMenu.y, minWidth: 224 }}
          header={t('proxies.visibleColumns')}
        />
      )}

      {ctxMenu && (
        <ProxiesContextMenu
          menu={ctxMenu}
          onClose={() => setCtxMenu(null)}
          onRunCheck={(id, tier) => mut.runCheckWithTier([id], tier)}
          onCopyAddr={(p) =>
            copyText(`${p.host}:${p.port}`, t('proxies.toastCopiedAddr', { addr: `${p.host}:${p.port}` }))
          }
          onAddTag={(id) => {
            setInlineTagProxyId(id);
            setInlineTagVal('');
          }}
          onSwapAll={openSwapAllPreview}
          onRotate={mut.handleRotate}
          onReveal={handleReveal}
          onDelete={(p) => mut.handleDeleteIds([p.id])}
        />
      )}

      <ImportProxiesModal
        open={importOpen}
        busy={busy}
        importRaw={importRaw}
        setImportRaw={setImportRaw}
        importProto={importProto}
        setImportProto={setImportProto}
        importKind={importKind}
        setImportKind={setImportKind}
        importTags={importTags}
        setImportTags={setImportTags}
        importMaxSlots={importMaxSlots}
        setImportMaxSlots={setImportMaxSlots}
        importAutoCheck={importAutoCheck}
        setImportAutoCheck={setImportAutoCheck}
        parsed={liveImportParsed}
        onClose={() => setImportOpen(false)}
        onCommit={handleCommitImport}
      />
      <BulkTagModal
        open={bulkTagOpen}
        count={sel.selected.size}
        value={bulkTagInput}
        setValue={setBulkTagInput}
        onClose={() => setBulkTagOpen(false)}
        onApply={handleBulkAddTag}
      />
      <BulkMetaModal
        open={bulkMetaOpen}
        count={sel.selected.size}
        slotsValue={bulkMetaSlots}
        setSlotsValue={setBulkMetaSlots}
        onClose={() => setBulkMetaOpen(false)}
        onClearExpiry={handleBulkClearExpiry}
        onApply={handleBulkMetaApply}
      />
      <SwapAllModal modal={swapModal} onClose={() => setSwapModal(null)} onConfirm={executeSwapAll} />
      <RevealSecretModal
        secret={revealModal}
        onClose={() => setRevealModal(null)}
        onCopyUrl={(url) => copyText(url, t('common.copied'))}
      />
      <ConfirmDeleteModal
        ids={confirmDeleteIds}
        onClose={() => setConfirmDeleteIds([])}
        onConfirm={async (ids) => {
          setConfirmDeleteIds([]);
          await mut.handleDeleteIds(ids);
        }}
      />
      <ShortcutsModal open={shortcutsOpen} onClose={() => setShortcutsOpen(false)} />
    </>
  );
}
