import { Fragment, type CSSProperties, type MouseEvent } from 'react';
import {
  ArrowDown,
  ArrowLeftRight,
  ArrowUp,
  ChevronDown,
  ChevronRight,
  Columns3,
  ExternalLink,
  Plus,
  RefreshCw,
} from 'lucide-react';
import type { TranslateFn } from '../i18n';
import { useI18n } from '../i18n/context';
import { formatCountryName, formatDateTime, formatExpiry } from '../i18n/format';
import type { CheckProgressEvent, CheckTier, ProxyStatus, ProxyView, SlotView } from '../types';
import { formatProxySlotTooltip, getProxySlotOccupancy } from '../utils/slotOccupancy';
import { CountryFlag } from './CountryFlag';
import {
  COLUMN_KEYS,
  columnLabel,
  computeAvgPing,
  formatDomainPillTooltip,
  formatIpTypeShort,
  formatPingTooltip,
  getEffectivePing,
  isExpiringSoon,
  pingColor,
  statusLabel,
  type ColumnKey,
  type GroupByKey,
  type SortKey,
  type SortState,
} from './proxyViewModel';
import { SHARDX_REF_URL, ShardXIcon } from './ShardXIcon';

export function StatusDot({ status, t }: { status: ProxyStatus; t: TranslateFn }) {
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

export function ColumnToggleMenu({
  columns,
  onToggle,
  className = 'ag-submenu',
  style,
  header,
}: {
  columns: Record<ColumnKey, boolean>;
  onToggle: (k: ColumnKey) => void;
  className?: string;
  style?: CSSProperties;
  header?: string;
}) {
  const { t } = useI18n();
  return (
    <div className={className} style={style} role="menu" onClick={(e) => e.stopPropagation()}>
      {header && <div className="ag-menu-header">{header}</div>}
      {COLUMN_KEYS.map((key) => (
        <button key={key} type="button" className="ag-menu-item" onClick={() => onToggle(key)}>
          <span>{columnLabel(key, t)}</span>
          <span className={`ag-toggle ${columns[key] ? 'on' : ''}`} />
        </button>
      ))}
    </div>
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
  active: SortState;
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

interface RowProps {
  p: ProxyView;
  idx: number;
  columns: Record<ColumnKey, boolean>;
  feedsLoaded: boolean;
  hasAnyProviderProxy: boolean;
  live?: CheckProgressEvent;
  isSelected: boolean;
  isInspected: boolean;
  bound: SlotView[];
  isChecking: boolean;
  refreshingFeeds: boolean;
  countryFilter: string | null;
  asnFilter: string | null;
  inlineTagProxyId: string | null;
  inlineTagVal: string;
  checkTier: CheckTier;
  onSetCountryFilter: (cc: string | null) => void;
  onSetAsnFilter: (asn: string | null) => void;
  onSetInlineTagProxyId: (id: string | null) => void;
  onSetInlineTagVal: (v: string) => void;
  onCommitInlineTag: (p: ProxyView) => void;
  onCheckboxMouseDown: (e: MouseEvent, idx: number, id: string) => void;
  onRowMouseEnter: (idx: number) => void;
  onToggleInspect: (id: string, isInspected: boolean) => void;
  onContextMenu: (e: MouseEvent, p: ProxyView) => void;
  onRunCheck: (ids: string[], tier: CheckTier) => void;
  onRefreshFeeds: () => void;
  onOpenSwapAll: (p: ProxyView) => void;
}

function ProxyIdentityCell({
  p,
  effStatus,
  hasAnyProviderProxy,
}: {
  p: ProxyView;
  effStatus: ProxyStatus;
  hasAnyProviderProxy: boolean;
}) {
  const { t } = useI18n();
  const hasCustomLabel = p.label.trim().length > 0 && p.label.trim() !== `${p.host}:${p.port}`;
  return (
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
                    ? `ShardX${p.provider_meta.order_id ? ` #${p.provider_meta.order_id}` : ''}`
                    : undefined
                }
              >
                {p.provider_meta?.provider_kind === 'shardx' && <ShardXIcon size={12} />}
              </span>
            )}
            <span className="pill mono" style={{ fontSize: 11, minWidth: 38, justifyContent: 'center' }}>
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
              <span className="pill pill-blue" style={{ fontSize: 11 }}>
                mob
              </span>
            )}
            {p.provider_meta?.del_np && (
              <span className="pill pill-red" style={{ fontSize: 11 }} title={t('proxies.delNpTitle')}>
                del-np
              </span>
            )}
            {p.provider_meta?.p0f_signature && (
              <span
                className="pill mono"
                style={{ fontSize: 11 }}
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
  );
}

function ProxyGeoCell({
  p,
  cc,
  exitIp,
  countryFilter,
  asnFilter,
  onSetCountryFilter,
  onSetAsnFilter,
}: {
  p: ProxyView;
  cc: string | null | undefined;
  exitIp: string | null | undefined;
  countryFilter: string | null;
  asnFilter: string | null;
  onSetCountryFilter: (cc: string | null) => void;
  onSetAsnFilter: (asn: string | null) => void;
}) {
  const { locale, t } = useI18n();
  const exitDiffers = Boolean(exitIp && exitIp !== p.host);
  return (
    <td onClick={(e) => e.stopPropagation()}>
      <div className="geo-top-line">
        {cc ? (
          <button
            type="button"
            className="inline-filter-btn"
            title={t('proxies.filterByCountryTitle', {
              country: formatCountryName(cc, p.intel?.country_name, locale) ?? cc,
            })}
            onClick={() => onSetCountryFilter(countryFilter === cc.toUpperCase() ? null : cc.toUpperCase())}
          >
            <CountryFlag code={cc} />
            <span className="mono" style={{ fontWeight: 500 }}>
              {cc}
            </span>
            {p.intel?.city && <span className="sec">{p.intel.city}</span>}
          </button>
        ) : (
          <span className="muted">—</span>
        )}
        {exitDiffers && (
          <span className="mono muted" style={{ fontSize: 11 }} title={t('proxies.exitDiffersTitle')}>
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
              onSetAsnFilter(asnFilter === k ? null : k);
            }
          }}
        >
          {p.intel.asn ? `AS${p.intel.asn} ` : ''}
          {p.intel.asn_org}
        </button>
      )}
    </td>
  );
}

function ProxyHealthCells({
  p,
  columns,
  feedsLoaded,
  live,
  bound,
  isChecking,
  refreshingFeeds,
  onRunCheck,
  onRefreshFeeds,
}: Pick<
  RowProps,
  'p' | 'columns' | 'feedsLoaded' | 'live' | 'bound' | 'isChecking' | 'refreshingFeeds' | 'onRunCheck' | 'onRefreshFeeds'
>) {
  const { locale, t } = useI18n();
  const ping = getEffectivePing(p, live);
  const fraud = live?.fraud_score ?? p.intel?.fraud_score;
  const slotOcc = getProxySlotOccupancy(p);
  const ipTypeShort = formatIpTypeShort(p.intel?.ip_type);
  const purityIsUnverified =
    !feedsLoaded && (fraud == null || fraud === 0) && (p.intel?.blocklist_hits.length ?? 0) === 0;

  return (
    <>
      {columns.latency && (
        <td className="mono" onClick={(e) => e.stopPropagation()}>
          <button
            type="button"
            className="ping-btn mono"
            title={formatPingTooltip(p, live, locale, t)}
            disabled={isChecking}
            onClick={() => onRunCheck([p.id], 'tier0_liveness')}
          >
            {isChecking ? (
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
      {columns.purity && (
        <td
          onClick={(e) => {
            if (purityIsUnverified) {
              e.stopPropagation();
              onRefreshFeeds();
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
                className={`pill mono ${fraud <= 20 ? 'pill-green' : fraud <= 50 ? 'pill-amber' : 'pill-red'}`}
                title={
                  p.intel?.blocklist_hits.length
                    ? t('proxies.purityMatchesTitle', { hits: p.intel.blocklist_hits.join(', ') })
                    : t('proxies.purityCleanTitle')
                }
              >
                {fraud}
                {p.intel && p.intel.blocklist_hits.length > 0 ? ` · ${p.intel.blocklist_hits.length}` : ''}
              </span>
            ) : (
              <span className="muted">—</span>
            )}
            {ipTypeShort && (
              <span
                className={`pill mono ${
                  ipTypeShort === 'ISP' ? 'pill-green' : ipTypeShort === 'MOB' ? 'pill-blue' : ''
                }`}
                style={{ fontSize: 11 }}
              >
                {ipTypeShort}
              </span>
            )}
          </div>
        </td>
      )}
      {columns.slots && (
        <td className="mono" title={formatProxySlotTooltip(p.id, bound, t('common.free'))}>
          <div className="slot-cell">
            <div className="row-flex" style={{ gap: 4 }}>
              <span className={slotOcc.isAtLimit ? 'pill pill-amber' : 'sec'}>
                {slotOcc.account}/{p.max_slots}
              </span>
              {slotOcc.aux > 0 && (
                <span className="muted" style={{ fontSize: 11 }}>
                  +{slotOcc.aux}
                </span>
              )}
            </div>
            <span className="slot-bar">
              <span
                className="slot-bar-fill"
                style={{
                  width: `${Math.round(slotOcc.ratio * 100)}%`,
                  background: slotOcc.isAtLimit
                    ? 'var(--amber)'
                    : slotOcc.ratio > 0
                    ? 'var(--blue)'
                    : 'transparent',
                }}
              />
            </span>
          </div>
        </td>
      )}
    </>
  );
}

function ProxyMetaCells(props: RowProps) {
  const { locale, t } = useI18n();
  const { p, columns } = props;
  const badDomains = p.domain_health.filter((d) => d.state !== 'healthy');

  return (
    <>
      {columns.tags && (
        <td onClick={(e) => e.stopPropagation()}>
          {props.inlineTagProxyId === p.id ? (
            <input
              className="inline-tag-input mono"
              autoFocus
              placeholder={t('proxies.tagPlaceholder')}
              value={props.inlineTagVal}
              onChange={(e) => props.onSetInlineTagVal(e.target.value)}
              onBlur={() => props.onCommitInlineTag(p)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') props.onCommitInlineTag(p);
                if (e.key === 'Escape') {
                  props.onSetInlineTagProxyId(null);
                  props.onSetInlineTagVal('');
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
                  props.onSetInlineTagProxyId(p.id);
                  props.onSetInlineTagVal('');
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
              {p.domain_health.length > 0 ? t('proxies.domainsOk', { count: p.domain_health.length }) : '—'}
            </span>
          ) : (
            <div className="row-flex" style={{ gap: 4 }}>
              {badDomains.slice(0, 2).map((d) => (
                <span
                  key={d.domain_key}
                  className={`pill ${d.state === 'banned' ? 'pill-red' : 'pill-amber'}`}
                  title={formatDomainPillTooltip(d, locale, t)}
                >
                  {d.domain_key}
                </span>
              ))}
              {badDomains.length > 2 && (
                <span
                  className="muted mono"
                  style={{ fontSize: 11 }}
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
                  color: p.provider_meta?.del_np
                    ? 'var(--red)'
                    : !p.provider_meta?.auto_renewal && isExpiringSoon(p.expires_at)
                    ? 'var(--amber)'
                    : undefined,
                }}
                title={formatDateTime(p.expires_at, locale)}
              >
                {formatExpiry(p.expires_at, t)}
              </span>
              {p.provider_meta?.auto_renewal && !p.provider_meta?.del_np && (
                <span className="muted" style={{ fontSize: 11 }} title={t('proxies.autoRenewTitle')}>
                  {t('proxies.autoShort')}
                </span>
              )}
            </div>
          ) : (
            <span className="muted">—</span>
          )}
        </td>
      )}
    </>
  );
}

function ProxyRow(props: RowProps) {
  const { t } = useI18n();
  const { p, idx, live, isSelected, isInspected, isChecking } = props;
  const effStatus = live?.status ?? p.status;
  return (
    <tr
      className={isInspected ? 'row-inspected' : isSelected ? 'row-selected' : undefined}
      onMouseEnter={() => props.onRowMouseEnter(idx)}
      onClick={() => props.onToggleInspect(p.id, isInspected)}
      onContextMenu={(e) => props.onContextMenu(e, p)}
    >
      <td
        className="cb-cell"
        onMouseDown={(e) => props.onCheckboxMouseDown(e, idx, p.id)}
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
      <ProxyIdentityCell
        p={p}
        effStatus={effStatus}
        hasAnyProviderProxy={props.hasAnyProviderProxy}
      />
      {props.columns.geo && (
        <ProxyGeoCell
          p={p}
          cc={live?.country_code ?? p.intel?.country_code}
          exitIp={live?.exit_ip ?? p.intel?.exit_ip}
          countryFilter={props.countryFilter}
          asnFilter={props.asnFilter}
          onSetCountryFilter={props.onSetCountryFilter}
          onSetAsnFilter={props.onSetAsnFilter}
        />
      )}
      <ProxyHealthCells {...props} />
      <ProxyMetaCells {...props} />
      <td style={{ textAlign: 'right' }} onClick={(e) => e.stopPropagation()}>
        <div className="row-actions">
          <button
            type="button"
            className="btn-icon"
            title={isChecking ? t('proxies.checkingTitle') : t('proxies.checkTitle')}
            disabled={isChecking}
            onClick={() => props.onRunCheck([p.id], props.checkTier)}
          >
            <RefreshCw size={13} className={isChecking ? 'pm-spin' : undefined} />
          </button>
          <button
            type="button"
            className="btn-icon"
            title={t('proxies.hotSwapTitle')}
            onClick={() => props.onOpenSwapAll(p)}
          >
            <ArrowLeftRight size={13} />
          </button>
        </div>
      </td>
    </tr>
  );
}

export interface ProxiesTableProps {
  totalProxies: number;
  filteredCount: number;
  groupedSections: Array<{ key: string; title: string; flagCode: string | null; items: ProxyView[] }>;
  groupBy: GroupByKey;
  collapsedGroups: Set<string>;
  onToggleCollapseGroup: (key: string) => void;
  columns: Record<ColumnKey, boolean>;
  visibleColCount: number;
  sortState: SortState;
  onToggleSort: (k: SortKey) => void;
  selected: Set<string>;
  onToggleAllVisible: () => void;
  onToggleGroupSelection: (items: ProxyView[]) => void;
  colsMenuOpen: boolean;
  onOpenColsMenu: (pos: { x: number; y: number } | null) => void;
  onOpenImport: () => void;
  flatRowIndexMap: Map<string, number>;
  liveProgress: Record<string, CheckProgressEvent>;
  slotsByProxy: Map<string, SlotView[]>;
  checkingIds: Set<string>;
  feedsLoaded: boolean;
  hasAnyProviderProxy: boolean;
  inspectedId: string | null;
  refreshingFeeds: boolean;
  countryFilter: string | null;
  asnFilter: string | null;
  inlineTagProxyId: string | null;
  inlineTagVal: string;
  checkTier: CheckTier;
  onSetCountryFilter: (cc: string | null) => void;
  onSetAsnFilter: (asn: string | null) => void;
  onSetInlineTagProxyId: (id: string | null) => void;
  onSetInlineTagVal: (v: string) => void;
  onCommitInlineTag: (p: ProxyView) => void;
  onCheckboxMouseDown: (e: MouseEvent, idx: number, id: string) => void;
  onRowMouseEnter: (idx: number) => void;
  onToggleInspect: (id: string, isInspected: boolean) => void;
  onRowContextMenu: (e: MouseEvent, p: ProxyView) => void;
  onRunCheck: (ids: string[], tier: CheckTier) => void;
  onRefreshFeeds: () => void;
  onOpenSwapAll: (p: ProxyView) => void;
}

function ProxiesTableEmpty({
  totalProxies,
  onOpenImport,
}: {
  totalProxies: number;
  onOpenImport: () => void;
}) {
  const { t } = useI18n();
  return (
    <div className="empty-state">
      <div style={{ fontWeight: 500, color: 'var(--text)' }}>
        {totalProxies === 0 ? t('proxies.emptyTitle') : t('proxies.emptyFilteredTitle')}
      </div>
      <div style={{ fontSize: 12.5, maxWidth: 420 }}>
        {totalProxies === 0 ? t('proxies.emptyDesc') : t('proxies.emptyFilteredDesc')}
      </div>
      {totalProxies === 0 && (
        <>
          <button type="button" className="btn btn-primary" style={{ marginTop: 4 }} onClick={onOpenImport}>
            <Plus size={14} /> {t('proxies.importEmptyBtn')}
          </button>
          <div className="row-flex muted" style={{ marginTop: 8, gap: 6, fontSize: 12 }}>
            <ShardXIcon size={12} />
            <span>{t('proxies.emptyShardXBefore')}</span>
            <a
              href={SHARDX_REF_URL}
              target="_blank"
              rel="noopener noreferrer"
              className="row-flex"
              style={{ gap: 4, color: 'var(--text-sec)', textDecoration: 'underline', textUnderlineOffset: 2 }}
            >
              {t('proxies.emptyShardXLink')}
              <ExternalLink size={11} />
            </a>
          </div>
        </>
      )}
    </div>
  );
}

function ProxiesTableHead(props: ProxiesTableProps) {
  const { t } = useI18n();
  return (
    <thead
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
        props.onOpenColsMenu({
          x: Math.max(8, Math.min(e.clientX, window.innerWidth - 244)),
          y: Math.max(8, Math.min(e.clientY, window.innerHeight - 290)),
        });
      }}
    >
      <tr>
        <th style={{ width: 34 }}>
          <input
            type="checkbox"
            aria-label={t('proxies.selectAllAria')}
            checked={props.filteredCount > 0 && props.selected.size === props.filteredCount}
            onChange={props.onToggleAllVisible}
          />
        </th>
        <SortTh label={t('proxies.col.proxy')} sortKey="proxy" active={props.sortState} onSort={props.onToggleSort} />
        {props.columns.geo && <SortTh label={t('proxies.col.geo')} sortKey="geo" active={props.sortState} onSort={props.onToggleSort} />}
        {props.columns.latency && <SortTh label={t('proxies.col.latency')} sortKey="latency" active={props.sortState} onSort={props.onToggleSort} />}
        {props.columns.purity && <SortTh label={t('proxies.col.purity')} sortKey="purity" active={props.sortState} onSort={props.onToggleSort} />}
        {props.columns.slots && <SortTh label={t('proxies.col.slots')} sortKey="slots" active={props.sortState} onSort={props.onToggleSort} />}
        {props.columns.tags && <th>{t('proxies.col.tags')}</th>}
        {props.columns.domains && <th>{t('proxies.col.domains')}</th>}
        {props.columns.expires && <SortTh label={t('proxies.col.expires')} sortKey="expires" active={props.sortState} onSort={props.onToggleSort} />}
        <th style={{ width: 76, textAlign: 'right' }}>
          <button
            type="button"
            className={`btn-icon thead-cols-btn ${props.colsMenuOpen ? 'open' : ''}`}
            title={t('proxies.columnsTitle')}
            onClick={(e) => {
              e.stopPropagation();
              if (props.colsMenuOpen) {
                props.onOpenColsMenu(null);
                return;
              }
              const rect = e.currentTarget.getBoundingClientRect();
              props.onOpenColsMenu({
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
  );
}

export function ProxiesTable(props: ProxiesTableProps) {
  const { t } = useI18n();
  if (props.filteredCount === 0) {
    return <ProxiesTableEmpty totalProxies={props.totalProxies} onOpenImport={props.onOpenImport} />;
  }
  return (
    <table className="data-grid">
      <ProxiesTableHead {...props} />
      <tbody>
        {props.groupedSections.map((group) => {
          const isCollapsed = props.collapsedGroups.has(group.key);
          const allGroupSelected =
            group.items.length > 0 && group.items.every((p) => props.selected.has(p.id));
          const groupAvgPing = computeAvgPing(group.items, props.liveProgress);

          return (
            <Fragment key={group.key}>
              {props.groupBy !== 'none' && (
                <tr className="group-header-row" onClick={() => props.onToggleCollapseGroup(group.key)}>
                  <td
                    onClick={(e) => {
                      e.stopPropagation();
                      props.onToggleGroupSelection(group.items);
                    }}
                  >
                    <input
                      type="checkbox"
                      checked={allGroupSelected}
                      aria-label={t('proxies.selectGroupAria', { title: group.title })}
                      onChange={() => {}}
                    />
                  </td>
                  <td colSpan={props.visibleColCount - 1}>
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
                group.items.map((p) => (
                  <ProxyRow
                    key={p.id}
                    p={p}
                    idx={props.flatRowIndexMap.get(p.id) ?? 0}
                    columns={props.columns}
                    feedsLoaded={props.feedsLoaded}
                    hasAnyProviderProxy={props.hasAnyProviderProxy}
                    live={props.liveProgress[p.id]}
                    isSelected={props.selected.has(p.id)}
                    isInspected={props.inspectedId === p.id}
                    bound={props.slotsByProxy.get(p.id) ?? []}
                    isChecking={props.checkingIds.has(p.id)}
                    refreshingFeeds={props.refreshingFeeds}
                    countryFilter={props.countryFilter}
                    asnFilter={props.asnFilter}
                    inlineTagProxyId={props.inlineTagProxyId}
                    inlineTagVal={props.inlineTagVal}
                    checkTier={props.checkTier}
                    onSetCountryFilter={props.onSetCountryFilter}
                    onSetAsnFilter={props.onSetAsnFilter}
                    onSetInlineTagProxyId={props.onSetInlineTagProxyId}
                    onSetInlineTagVal={props.onSetInlineTagVal}
                    onCommitInlineTag={props.onCommitInlineTag}
                    onCheckboxMouseDown={props.onCheckboxMouseDown}
                    onRowMouseEnter={props.onRowMouseEnter}
                    onToggleInspect={props.onToggleInspect}
                    onContextMenu={props.onRowContextMenu}
                    onRunCheck={props.onRunCheck}
                    onRefreshFeeds={props.onRefreshFeeds}
                    onOpenSwapAll={props.onOpenSwapAll}
                  />
                ))}
            </Fragment>
          );
        })}
      </tbody>
    </table>
  );
}
