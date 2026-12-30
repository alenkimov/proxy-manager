import type { Locale, TranslateFn } from '../i18n';
import { formatCountryName, formatTime } from '../i18n/format.ts';
import type { CheckProgressEvent, CheckTier, ProxyKind, ProxyStatus, ProxyView } from '../types';

export type ColumnKey = 'geo' | 'latency' | 'purity' | 'slots' | 'tags' | 'domains' | 'expires';
export type SortKey = 'proxy' | 'geo' | 'latency' | 'purity' | 'slots' | 'expires';
export type SortDir = 'asc' | 'desc';
export type SortState = { key: SortKey; dir: SortDir } | null;
export type GroupByKey = 'none' | 'country' | 'asn' | 'status' | 'tag';
export type StatusFilter = 'all' | 'active' | 'degraded' | 'dead' | 'banned';

export const DEFAULT_COLUMNS: Record<ColumnKey, boolean> = {
  geo: true,
  latency: true,
  purity: true,
  slots: true,
  tags: true,
  domains: true,
  expires: false,
};

export const COLUMN_KEYS: ColumnKey[] = ['geo', 'latency', 'purity', 'slots', 'tags', 'domains', 'expires'];

const GROUP_KEYS: ReadonlySet<string> = new Set(['none', 'country', 'asn', 'status', 'tag']);

export function readStoredJson<T>(key: string, fallback: T): T {
  try {
    const saved = localStorage.getItem(key);
    if (saved) return JSON.parse(saved) as T;
  } catch {
    // localStorage is optional convenience state (private browsing / quota full).
  }
  return fallback;
}

export function writeStoredJson(key: string, value: unknown): void {
  try {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // localStorage is optional convenience state (private browsing / quota full).
  }
}

export function readStoredGroupBy(): GroupByKey {
  try {
    const saved = localStorage.getItem('pm_groupby_v1');
    if (saved && GROUP_KEYS.has(saved)) return saved as GroupByKey;
  } catch {
    // localStorage is optional convenience state.
  }
  return 'none';
}

export function writeStoredGroupBy(g: GroupByKey): void {
  try {
    localStorage.setItem('pm_groupby_v1', g);
  } catch {
    // localStorage is optional convenience state.
  }
}

export function parseTagList(raw: string, normalize = true): string[] {
  return raw
    .split(/[,\s]+/)
    .map((s) => (normalize ? s.trim().replace(/^#/, '').toLowerCase() : s.trim()))
    .filter(Boolean);
}

/** Converts a UTC ISO timestamp to local `YYYY-MM-DDTHH:mm` for `<input type="datetime-local">`. */
export function formatUtcToLocalInput(iso: string | null | undefined): string {
  if (!iso) return '';
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '';
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

/** Converts a `datetime-local` input string back to UTC ISO, returning null when cleared. */
export function parseLocalInputToIso(localValue: string): string | null {
  const trimmed = localValue.trim();
  if (!trimmed) return null;
  const d = new Date(trimmed);
  if (Number.isNaN(d.getTime())) return null;
  return d.toISOString();
}

export function getEffectivePing(p: ProxyView, live?: CheckProgressEvent): number | null {
  return live?.connect_ms ?? live?.ping_ms ?? p.intel?.connect_ms ?? p.intel?.ping_ms ?? null;
}

export function computeAvgPing(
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

export function computeFooterStats(
  items: ProxyView[],
  liveProgress: Record<string, CheckProgressEvent>
): { countries: number; asns: number; avgPing: number | null } {
  const countries = new Set<string>();
  const asns = new Set<number>();
  for (const p of items) {
    if (p.intel?.country_code) countries.add(p.intel.country_code.toUpperCase());
    if (p.intel?.asn) asns.add(p.intel.asn);
  }
  return {
    countries: countries.size,
    asns: asns.size,
    avgPing: computeAvgPing(items, liveProgress),
  };
}

export function filterAndSortProxies(
  proxies: ProxyView[],
  opts: {
    search: string;
    statusFilter: StatusFilter;
    activeTag: string | null;
    countryFilter: string | null;
    asnFilter: string | null;
    sortState: SortState;
    liveProgress: Record<string, CheckProgressEvent>;
    slotOccupancy: (p: ProxyView) => { account: number; aux: number };
  }
): ProxyView[] {
  const q = opts.search.trim().toLowerCase();
  const list = proxies.filter((p) => {
    if (opts.statusFilter === 'active' && p.status !== 'active') return false;
    if (opts.statusFilter === 'degraded' && p.status !== 'degraded') return false;
    if (
      opts.statusFilter === 'dead' &&
      p.status !== 'payment_required' &&
      p.status !== 'expired' &&
      p.status !== 'disabled'
    ) {
      return false;
    }
    if (opts.statusFilter === 'banned' && !p.domain_health.some((d) => d.state === 'banned')) {
      return false;
    }
    if (opts.activeTag && !p.tags.includes(opts.activeTag)) return false;
    if (opts.countryFilter && (p.intel?.country_code ?? '').toUpperCase() !== opts.countryFilter) {
      return false;
    }
    if (opts.asnFilter && (p.intel?.asn ? `AS${p.intel.asn}` : '') !== opts.asnFilter) {
      return false;
    }
    if (!q) return true;
    return [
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
      .toLowerCase()
      .includes(q);
  });

  if (!opts.sortState) return list;
  const { key, dir } = opts.sortState;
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
      case 'latency':
        return (
          ((getEffectivePing(a, opts.liveProgress[a.id]) ?? 999_999) -
            (getEffectivePing(b, opts.liveProgress[b.id]) ?? 999_999)) *
          mul
        );
      case 'purity':
        return (
          ((opts.liveProgress[a.id]?.fraud_score ?? a.intel?.fraud_score ?? 999) -
            (opts.liveProgress[b.id]?.fraud_score ?? b.intel?.fraud_score ?? 999)) *
          mul
        );
      case 'slots': {
        const oa = opts.slotOccupancy(a);
        const ob = opts.slotOccupancy(b);
        const diff = oa.account / Math.max(1, a.max_slots) - ob.account / Math.max(1, b.max_slots);
        return (diff !== 0 ? diff : oa.aux - ob.aux) * mul;
      }
      case 'expires': {
        const ea = a.expires_at ? new Date(a.expires_at).getTime() : Number.MAX_SAFE_INTEGER;
        const eb = b.expires_at ? new Date(b.expires_at).getTime() : Number.MAX_SAFE_INTEGER;
        return (ea - eb) * mul;
      }
    }
  });
}

export function groupProxies(
  items: ProxyView[],
  groupBy: GroupByKey,
  locale: Locale,
  t: TranslateFn
): Array<{ key: string; title: string; flagCode: string | null; items: ProxyView[] }> {
  if (groupBy === 'none') {
    return [{ key: '__all__', title: '', flagCode: null, items }];
  }
  const map = new Map<string, { title: string; flagCode: string | null; items: ProxyView[] }>();
  for (const p of items) {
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
}

export function columnLabel(key: ColumnKey, t: TranslateFn): string {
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

export function pingColor(ms: number): string {
  if (ms < 180) return 'var(--green)';
  if (ms <= 250) return 'var(--text)';
  if (ms <= 450) return 'var(--amber)';
  return 'var(--red)';
}

export function formatPingTooltip(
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

export function formatIpTypeShort(t: string | null | undefined): string | null {
  if (!t) return null;
  const l = t.toLowerCase();
  if (l === 'isp') return 'ISP';
  if (l === 'hosting' || l === 'datacenter') return 'DC';
  if (l === 'mobile') return 'MOB';
  return null;
}

export function ipTypeLabel(raw: string, t: TranslateFn): string {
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

export function kindLabel(kind: ProxyKind, t: TranslateFn): string {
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

export function statusLabel(status: ProxyStatus, t: TranslateFn): string {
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

export function isExpiringSoon(iso: string): boolean {
  const hrs = (new Date(iso).getTime() - Date.now()) / 3600_000;
  return hrs >= 0 && hrs <= 72;
}

export function groupLabel(g: GroupByKey, t: TranslateFn): string {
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

export function sortLabel(s: SortState, t: TranslateFn): string {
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

export function formatDomainPillTooltip(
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

export function tierShortLabel(t: CheckTier): string {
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
