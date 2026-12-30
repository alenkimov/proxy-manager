import { useEffect, useRef, type Dispatch, type RefObject, type SetStateAction } from 'react';
import type { TranslateFn, TranslatePluralFn } from '../i18n';
import type { CheckTier, ProxyView } from '../types';

export interface ProxiesKeyboardArgs {
  anyModalOpen: boolean;
  search: string;
  setSearch: (v: string) => void;
  searchInputRef: RefObject<HTMLInputElement | null>;
  filteredAndSorted: ProxyView[];
  selected: Set<string>;
  setSelected: Dispatch<SetStateAction<Set<string>>>;
  inspectedId: string | null;
  setInspectedId: (id: string | null) => void;
  inspectedProxy: ProxyView | null;
  flatRowIndexMap: Map<string, number>;
  checkTier: CheckTier;
  runCheckWithTier: (ids: string[], tier: CheckTier) => void;
  setImportOpen: (v: boolean) => void;
  setBulkTagOpen: (v: boolean) => void;
  setInlineTagProxyId: (id: string | null) => void;
  setInlineTagVal: (v: string) => void;
  setConfirmDeleteIds: (ids: string[]) => void;
  setShortcutsOpen: (v: boolean) => void;
  dismissMenus: () => boolean;
  onCopyText: (text: string, okToast: string) => void;
  t: TranslateFn;
  tp: TranslatePluralFn;
  onToast: (msg: string) => void;
}

function isEditableTarget(target: HTMLElement | null): boolean {
  return (
    Boolean(target) &&
    (target!.tagName === 'INPUT' ||
      target!.tagName === 'TEXTAREA' ||
      target!.tagName === 'SELECT' ||
      target!.isContentEditable)
  );
}

function handleModKey(e: KeyboardEvent, args: ProxiesKeyboardArgs): boolean {
  if (e.code === 'KeyA') {
    e.preventDefault();
    if (args.filteredAndSorted.length === 0) return true;
    if (args.selected.size === args.filteredAndSorted.length) {
      args.setSelected(new Set());
    } else {
      args.setSelected(new Set(args.filteredAndSorted.map((p) => p.id)));
      args.onToast(args.tp('proxies.toastSelectedCount', args.filteredAndSorted.length));
    }
    return true;
  }
  if (e.code === 'KeyC') {
    const textSel = window.getSelection()?.toString() ?? '';
    if (textSel.length > 0) return true;
    const targets =
      args.selected.size > 0
        ? args.filteredAndSorted.filter((p) => args.selected.has(p.id))
        : args.inspectedProxy
        ? [args.inspectedProxy]
        : [];
    if (targets.length > 0) {
      e.preventDefault();
      const lines = targets.map((p) => `${p.host}:${p.port}`);
      const okMsg =
        targets.length === 1
          ? args.t('proxies.toastCopiedAddr', { addr: lines[0] })
          : args.tp('proxies.toastCopiedAddrCount', lines.length);
      args.onCopyText(lines.join('\n'), okMsg);
    }
    return true;
  }
  return false;
}

function handleNavigationAndActions(e: KeyboardEvent, args: ProxiesKeyboardArgs): void {
  const { code } = e;
  const activeIds =
    args.selected.size > 0
      ? Array.from(args.selected)
      : args.inspectedId
      ? [args.inspectedId]
      : [];

  if (e.key === '/') {
    e.preventDefault();
    args.searchInputRef.current?.focus();
    args.searchInputRef.current?.select();
  } else if (e.key === '?') {
    e.preventDefault();
    args.setShortcutsOpen(true);
  } else if (e.key === 'Escape') {
    if (args.dismissMenus()) return;
    if (args.inspectedId) args.setInspectedId(null);
    else if (args.selected.size > 0) args.setSelected(new Set());
  } else if (e.key === 'ArrowDown' || code === 'KeyJ') {
    if (args.filteredAndSorted.length === 0) return;
    e.preventDefault();
    const curIdx = args.inspectedId ? args.flatRowIndexMap.get(args.inspectedId) ?? -1 : -1;
    args.setInspectedId(
      args.filteredAndSorted[Math.min(args.filteredAndSorted.length - 1, curIdx + 1)].id
    );
  } else if (e.key === 'ArrowUp' || code === 'KeyK') {
    if (args.filteredAndSorted.length === 0) return;
    e.preventDefault();
    const len = args.filteredAndSorted.length;
    const curIdx = args.inspectedId ? args.flatRowIndexMap.get(args.inspectedId) ?? len : len;
    args.setInspectedId(args.filteredAndSorted[Math.max(0, curIdx - 1)].id);
  } else if (e.key === ' ' && args.inspectedId) {
    e.preventDefault();
    const id = args.inspectedId;
    args.setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  } else if (code === 'KeyR' && activeIds.length > 0) {
    e.preventDefault();
    args.runCheckWithTier(activeIds, args.checkTier);
  } else if (code === 'KeyI') {
    e.preventDefault();
    args.setImportOpen(true);
  } else if (code === 'KeyT') {
    if (args.selected.size > 0) {
      e.preventDefault();
      args.setBulkTagOpen(true);
    } else if (args.inspectedId) {
      e.preventDefault();
      args.setInlineTagProxyId(args.inspectedId);
      args.setInlineTagVal('');
    }
  } else if ((e.key === 'Delete' || e.key === 'Backspace') && activeIds.length > 0) {
    e.preventDefault();
    args.setConfirmDeleteIds(activeIds);
  }
}

export function useProxiesKeyboard(args: ProxiesKeyboardArgs): void {
  const argsRef = useRef(args);
  argsRef.current = args;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const cur = argsRef.current;
      const target = e.target as HTMLElement | null;
      const mod = e.ctrlKey || e.metaKey;

      if (mod && !e.altKey && e.code === 'KeyF' && !cur.anyModalOpen) {
        e.preventDefault();
        cur.searchInputRef.current?.focus();
        cur.searchInputRef.current?.select();
        return;
      }
      if (e.key === 'Escape' && target === cur.searchInputRef.current) {
        e.preventDefault();
        if (cur.search) cur.setSearch('');
        else cur.searchInputRef.current?.blur();
        return;
      }
      if (isEditableTarget(target) || cur.anyModalOpen) return;
      if (mod && !e.altKey) {
        handleModKey(e, cur);
        return;
      }
      if (mod || e.altKey) return;
      handleNavigationAndActions(e, cur);
    };

    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);
}
