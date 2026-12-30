import {
  ArrowLeftRight,
  Check,
  ChevronUp,
  Copy,
  Download,
  Eye,
  RefreshCw,
  RotateCw,
  ShieldAlert,
  SlidersHorizontal,
  Tag,
  Trash2,
  X,
} from 'lucide-react';
import { useI18n } from '../i18n/context';
import type { CheckTier, ProxyView } from '../types';
import { tierShortLabel } from './proxyViewModel';

export function ProxiesBulkDock({
  selected,
  checkingIds,
  checkTier,
  setCheckTier,
  probeDomains,
  setProbeDomains,
  dockCheckOpen,
  setDockCheckOpen,
  onRunCheck,
  onOpenBulkTag,
  onOpenBulkMeta,
  onExport,
  onDelete,
  onClear,
}: {
  selected: Set<string>;
  checkingIds: Set<string>;
  checkTier: CheckTier;
  setCheckTier: (t: CheckTier) => void;
  probeDomains: string;
  setProbeDomains: (v: string) => void;
  dockCheckOpen: boolean;
  setDockCheckOpen: (fn: (v: boolean) => boolean) => void;
  onRunCheck: (ids: string[], tier: CheckTier) => void;
  onOpenBulkTag: () => void;
  onOpenBulkMeta: () => void;
  onExport: () => void;
  onDelete: () => void;
  onClear: () => void;
}) {
  const { t } = useI18n();
  const ids = Array.from(selected);
  return (
    <div className="bulk-dock" role="toolbar" aria-label={t('proxies.bulkToolbarAria')}>
      <span className="bulk-count mono">{t('proxies.bulkSelected', { count: selected.size })}</span>
      <div className="split-btn-group" onClick={(e) => e.stopPropagation()}>
        <button
          type="button"
          className="btn btn-xs split-btn-main"
          onClick={() => {
            setDockCheckOpen(() => false);
            onRunCheck(ids, checkTier);
          }}
        >
          <RefreshCw
            size={12}
            className={ids.some((id) => checkingIds.has(id)) ? 'pm-spin' : undefined}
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
                  setDockCheckOpen(() => false);
                  onRunCheck(ids, tier);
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
              <span style={{ fontSize: 11.5, fontWeight: 500 }}>{t('proxies.tier3Title')}</span>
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
                      setDockCheckOpen(() => false);
                      onRunCheck(ids, 'tier3_domains');
                    }
                  }}
                />
                <button
                  type="button"
                  className="btn btn-xs btn-primary"
                  disabled={!probeDomains.trim()}
                  onClick={() => {
                    setCheckTier('tier3_domains');
                    setDockCheckOpen(() => false);
                    onRunCheck(ids, 'tier3_domains');
                  }}
                >
                  {t('proxies.runBtn')}
                </button>
              </div>
            </div>
          </div>
        )}
      </div>
      <button type="button" className="btn btn-xs" onClick={onOpenBulkTag}>
        <Tag size={12} /> {t('proxies.bulkTagsBtn')}
      </button>
      <button type="button" className="btn btn-xs" onClick={onOpenBulkMeta}>
        <SlidersHorizontal size={12} /> {t('proxies.bulkSlotLimitBtn')}
      </button>
      <button type="button" className="btn btn-xs" onClick={onExport}>
        <Download size={12} /> {t('proxies.bulkExportBtn')}
      </button>
      <button type="button" className="btn btn-xs btn-danger" onClick={onDelete}>
        <Trash2 size={12} /> {t('proxies.bulkDeleteBtn')}
      </button>
      <button
        type="button"
        className="btn-icon"
        title={t('proxies.clearSelectionTitle')}
        onClick={onClear}
      >
        <X size={13} />
      </button>
    </div>
  );
}

export function ProxiesContextMenu({
  menu,
  onClose,
  onRunCheck,
  onCopyAddr,
  onAddTag,
  onSwapAll,
  onRotate,
  onReveal,
  onDelete,
}: {
  menu: { x: number; y: number; proxy: ProxyView };
  onClose: () => void;
  onRunCheck: (id: string, tier: CheckTier) => void;
  onCopyAddr: (p: ProxyView) => void;
  onAddTag: (id: string) => void;
  onSwapAll: (p: ProxyView) => void;
  onRotate: (p: ProxyView) => void;
  onReveal: (p: ProxyView) => void;
  onDelete: (p: ProxyView) => void;
}) {
  const { t } = useI18n();
  const p = menu.proxy;
  const act = (fn: () => void) => () => {
    onClose();
    fn();
  };
  return (
    <div
      className="ctx-menu"
      style={{ left: menu.x, top: menu.y }}
      role="menu"
      onClick={(e) => e.stopPropagation()}
    >
      <button type="button" className="ctx-item" onClick={act(() => onRunCheck(p.id, 'tier0_liveness'))}>
        <RefreshCw size={13} /> {t('proxies.ctxQuickPing')}
      </button>
      <button type="button" className="ctx-item" onClick={act(() => onRunCheck(p.id, 'tier1_intel'))}>
        <RefreshCw size={13} /> {t('proxies.ctxFullCheck')}
      </button>
      <button type="button" className="ctx-item" onClick={act(() => onRunCheck(p.id, 'tier2_fraud'))}>
        <ShieldAlert size={13} /> {t('proxies.ctxPassiveFraud')}
      </button>
      <div className="ctx-sep" />
      <button type="button" className="ctx-item" onClick={act(() => onCopyAddr(p))}>
        <Copy size={13} /> {t('proxies.ctxCopyHostPort')}
      </button>
      <button type="button" className="ctx-item" onClick={act(() => onAddTag(p.id))}>
        <Tag size={13} /> {t('proxies.ctxAddTag')}
      </button>
      <button type="button" className="ctx-item" onClick={act(() => onSwapAll(p))}>
        <ArrowLeftRight size={13} /> {t('proxies.ctxHotSwap')}
      </button>
      {p.has_rotation_url && (
        <button type="button" className="ctx-item" onClick={act(() => onRotate(p))}>
          <RotateCw size={13} /> {t('proxies.ctxRotateMobile')}
        </button>
      )}
      <button type="button" className="ctx-item" onClick={act(() => onReveal(p))}>
        <Eye size={13} /> {t('proxies.ctxRevealSecret')}
      </button>
      <div className="ctx-sep" />
      <button type="button" className="ctx-item ctx-danger" onClick={act(() => onDelete(p))}>
        <Trash2 size={13} /> {t('proxies.ctxDeleteProxy')}
      </button>
    </div>
  );
}
