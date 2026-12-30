import type { RefObject } from 'react';
import {
  ArrowDown,
  ArrowUp,
  Check,
  ChevronRight,
  Plus,
  Search,
  SlidersHorizontal,
  X,
} from 'lucide-react';
import { useI18n } from '../i18n/context';
import { CountryFlag } from './CountryFlag';
import { ColumnToggleMenu } from './ProxiesTable';
import {
  COLUMN_KEYS,
  groupLabel,
  sortLabel,
  type ColumnKey,
  type GroupByKey,
  type SortKey,
  type SortState,
  type StatusFilter,
} from './proxyViewModel';

export interface ProxiesCommandBarProps {
  totalCount: number;
  activeTag: string | null;
  onClearTag: () => void;
  countryFilter: string | null;
  onClearCountry: () => void;
  asnFilter: string | null;
  onClearAsn: () => void;
  statusFilter: StatusFilter;
  onStatusFilter: (k: StatusFilter) => void;
  search: string;
  onSearch: (v: string) => void;
  searchInputRef: RefObject<HTMLInputElement | null>;
  groupBy: GroupByKey;
  onChangeGroupBy: (g: GroupByKey) => void;
  sortState: SortState;
  onResetSort: () => void;
  onToggleSort: (k: SortKey) => void;
  columns: Record<ColumnKey, boolean>;
  onToggleColumn: (k: ColumnKey) => void;
  viewMenuOpen: boolean;
  setViewMenuOpen: (fn: (v: boolean) => boolean) => void;
  viewSubmenu: 'group' | 'sort' | 'cols' | null;
  setViewSubmenu: (v: 'group' | 'sort' | 'cols' | null) => void;
  onCloseOtherMenus: () => void;
  onOpenImport: () => void;
}

function ProxiesViewMenu({
  groupBy,
  onChangeGroupBy,
  sortState,
  onResetSort,
  onToggleSort,
  columns,
  onToggleColumn,
  viewSubmenu,
  setViewSubmenu,
  onClose,
}: Pick<
  ProxiesCommandBarProps,
  | 'groupBy'
  | 'onChangeGroupBy'
  | 'sortState'
  | 'onResetSort'
  | 'onToggleSort'
  | 'columns'
  | 'onToggleColumn'
  | 'viewSubmenu'
  | 'setViewSubmenu'
> & { onClose: () => void }) {
  const { t } = useI18n();
  return (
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
                  onChangeGroupBy(k);
                  onClose();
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
                onResetSort();
                onClose();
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
                  onToggleSort(k);
                  onClose();
                }}
              >
                <span>{lbl}</span>
                {sortState?.key === k &&
                  (sortState.dir === 'asc' ? <ArrowUp size={12} /> : <ArrowDown size={12} />)}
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
          <ColumnToggleMenu columns={columns} onToggle={onToggleColumn} style={{ minWidth: 204 }} />
        )}
      </div>
    </div>
  );
}

export function ProxiesCommandBar(props: ProxiesCommandBarProps) {
  const { t } = useI18n();
  const closeView = () => {
    props.setViewMenuOpen(() => false);
    props.setViewSubmenu(null);
  };

  return (
    <header className="command-bar">
      <div className="command-left">
        <span className="page-title">{t('proxies.title')}</span>
        {props.activeTag && (
          <button type="button" className="pill pill-blue" onClick={props.onClearTag} title={t('proxies.clearTagTitle')}>
            #{props.activeTag} <X size={11} />
          </button>
        )}
        {props.countryFilter && (
          <button type="button" className="pill pill-blue" onClick={props.onClearCountry} title={t('proxies.clearCountryTitle')}>
            <CountryFlag code={props.countryFilter} /> {props.countryFilter} <X size={11} />
          </button>
        )}
        {props.asnFilter && (
          <button type="button" className="pill pill-blue mono" onClick={props.onClearAsn} title={t('proxies.clearAsnTitle')}>
            {props.asnFilter} <X size={11} />
          </button>
        )}
        <div className="segmented" role="tablist" aria-label={t('proxies.statusFilterAria')}>
          {(
            [
              ['all', t('proxies.filterAll', { count: props.totalCount })],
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
              aria-selected={props.statusFilter === k}
              className={`seg-btn ${props.statusFilter === k ? 'active' : ''}`}
              onClick={() => props.onStatusFilter(k)}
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
            ref={props.searchInputRef}
            className="search-input"
            type="search"
            title={t('proxies.searchTitle')}
            placeholder={t('proxies.searchPlaceholder')}
            value={props.search}
            onChange={(e) => props.onSearch(e.target.value)}
          />
          <span className="search-kbd">/</span>
        </div>

        <div className="popover-wrap" onClick={(e) => e.stopPropagation()}>
          <button
            type="button"
            className="btn"
            style={
              props.groupBy !== 'none' || props.sortState !== null
                ? { borderColor: 'var(--border-strong)', background: 'var(--bg-active)' }
                : undefined
            }
            onClick={() => {
              props.setViewMenuOpen((v) => !v);
              props.setViewSubmenu(null);
              props.onCloseOtherMenus();
            }}
            title={t('proxies.viewMenuTitle')}
            aria-expanded={props.viewMenuOpen}
          >
            <SlidersHorizontal size={13} />
          </button>

          {props.viewMenuOpen && <ProxiesViewMenu {...props} onClose={closeView} />}
        </div>

        <button type="button" className="btn btn-primary" onClick={props.onOpenImport}>
          <Plus size={14} /> {t('proxies.importBtn')}
        </button>
      </div>
    </header>
  );
}
