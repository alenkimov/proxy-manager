import { ApiClientError } from './i18n/backend';
import type {
  AlertView,
  CheckTier,
  EventLogEntry,
  FeedsStatus,
  ImportPreviewItem,
  ProjectView,
  ProviderView,
  ProxyKind,
  ProxyProtocol,
  ProxyView,
  ReleaseManifest,
  RevealedProxySecret,
  ShardXCachedState,
  SlotView,
  SummaryResponse,
  SwapPreviewItem,
  VersionResponse,
} from './types';

async function rootFetch<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(path, {
    headers: { Accept: 'application/json', ...(init?.headers ?? {}) },
    ...init,
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) {
    throw new ApiClientError(data?.error || `HTTP ${res.status}`, {
      code: typeof data?.error_code === 'string' ? data.error_code : undefined,
      params:
        data?.error_params && typeof data.error_params === 'object'
          ? (data.error_params as Record<string, unknown>)
          : undefined,
      status: res.status,
    });
  }
  return data as T;
}

async function apiFetch<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(`/api/v1${path}`, {
    headers: { 'Content-Type': 'application/json', ...(init?.headers ?? {}) },
    ...init,
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) {
    throw new ApiClientError(data?.error || `HTTP ${res.status}`, {
      code: typeof data?.error_code === 'string' ? data.error_code : undefined,
      params:
        data?.error_params && typeof data.error_params === 'object'
          ? (data.error_params as Record<string, unknown>)
          : undefined,
      status: res.status,
    });
  }
  return data as T;
}

export const api = {
  getSummary: () => apiFetch<SummaryResponse>('/summary'),
  listProxies: () => apiFetch<{ proxies: ProxyView[] }>('/proxies'),
  importProxies: (body: {
    raw: string;
    default_protocol: ProxyProtocol;
    default_kind: ProxyKind;
    default_tags: string[];
    max_slots: number;
    expires_at?: string | null;
    dry_run: boolean;
    auto_check?: boolean;
  }) =>
    apiFetch<{
      dry_run: boolean;
      preview?: ImportPreviewItem[];
      report?: { imported: number; updated: number; skipped_duplicates: number; proxy_ids: string[] };
      errors: { line_number: number; reason: string }[];
      duplicates_in_batch: number;
    }>('/proxies/import', { method: 'POST', body: JSON.stringify(body) }),
  patchProxy: (id: string, patch: Record<string, unknown>) =>
    apiFetch<{ ok: boolean }>(`/proxies/${encodeURIComponent(id)}`, {
      method: 'PATCH',
      body: JSON.stringify(patch),
    }),
  deleteProxy: (id: string) =>
    apiFetch<{ ok: boolean }>(`/proxies/${encodeURIComponent(id)}`, { method: 'DELETE' }),
  revealProxy: (id: string) =>
    apiFetch<RevealedProxySecret>(`/proxies/${encodeURIComponent(id)}/reveal`, { method: 'POST' }),
  checkProxies: (proxy_ids: string[], tier: CheckTier, domains: string[] = []) =>
    apiFetch<{
      started: boolean;
      total: number;
      skipped_in_flight: number;
      started_ids: string[];
    }>('/proxies/check', {
      method: 'POST',
      body: JSON.stringify({ proxy_ids, tier, domains }),
    }),
  rotateProxy: (id: string) =>
    apiFetch<{
      proxy_id: string;
      before_ip: string | null;
      after_ip: string | null;
      ip_changed: boolean;
      poll_attempts: number;
    }>(`/proxies/${encodeURIComponent(id)}/rotate`, { method: 'POST' }),
  swapAllOnProxy: (id: string, dry_run: boolean) =>
    apiFetch<{ dry_run: boolean; plan: SwapPreviewItem[]; cancelled_tunnels: number }>(
      `/proxies/${encodeURIComponent(id)}/swap-all`,
      { method: 'POST', body: JSON.stringify({ dry_run }) }
    ),
  banDomain: (id: string, domain: string, ttl_minutes?: number, reason = 'manual_ban') =>
    apiFetch<{ ok: boolean }>(
      `/proxies/${encodeURIComponent(id)}/domains/${encodeURIComponent(domain)}/ban`,
      { method: 'POST', body: JSON.stringify({ ttl_minutes, reason }) }
    ),
  unbanDomain: (id: string, domain: string) =>
    apiFetch<{ ok: boolean }>(
      `/proxies/${encodeURIComponent(id)}/domains/${encodeURIComponent(domain)}/unban`,
      { method: 'POST' }
    ),

  listProjects: () => apiFetch<{ projects: ProjectView[] }>('/projects'),
  createProject: (body: {
    slug: string;
    name: string;
    declared_domains: string[];
    exclusive_domains: string[];
    default_max_accounts_per_proxy: number;
    allow_direct_credentials?: boolean;
  }) => apiFetch<{ project: ProjectView }>('/projects', { method: 'POST', body: JSON.stringify(body) }),

  listSlots: () => apiFetch<{ slots: SlotView[] }>('/slots'),
  ensureSlot: (body: {
    project: string;
    external_identity_id: string;
    label: string;
    required_tags: string[];
    target_domains: string[];
    isolation_mode: 'shared_by_domain' | 'exclusive_proxy' | 'shared_readonly';
    failover_mode: 'per_domain' | 'whole_slot';
    max_accounts_per_proxy_override?: number | null;
    preferred_proxy_id?: string | null;
    pinned?: boolean;
  }) => apiFetch<{ slot: SlotView }>('/slots/ensure', { method: 'POST', body: JSON.stringify(body) }),
  swapSlot: (id: string, target_proxy_id?: string | null) =>
    apiFetch<{ slot: SlotView; cancelled_tunnels: number }>(
      `/slots/${encodeURIComponent(id)}/swap`,
      { method: 'POST', body: JSON.stringify({ target_proxy_id }) }
    ),
  deleteSlot: (id: string) =>
    apiFetch<{ ok: boolean }>(`/slots/${encodeURIComponent(id)}`, { method: 'DELETE' }),

  listAlerts: (only_unacked = false) =>
    apiFetch<{ alerts: AlertView[] }>(`/alerts?only_unacked=${only_unacked}`),
  ackAlert: (id: string) =>
    apiFetch<{ ok: boolean }>(`/alerts/${encodeURIComponent(id)}/ack`, { method: 'POST' }),
  ackAllAlerts: () =>
    apiFetch<{ ok: boolean; acknowledged: number }>('/alerts/ack-all', { method: 'POST' }),
  listActivity: (limit = 100) => apiFetch<{ events: EventLogEntry[] }>(`/activity?limit=${limit}`),
  refreshFeeds: () => apiFetch<FeedsStatus>('/feeds/refresh', { method: 'POST' }),

  // Providers & ShardX Cloud API
  listProviders: () => apiFetch<{ providers: ProviderView[] }>('/providers'),
  upsertShardXProvider: (body: {
    name?: string;
    api_key?: string;
    preferred_protocol: ProxyProtocol;
    sync_enabled: boolean;
    sync_now: boolean;
  }) =>
    apiFetch<{
      provider: ProviderView;
      sync_report?: {
        imported: number;
        updated: number;
        expired: number;
        total_active: number;
      } | null;
    }>('/providers/shardx', { method: 'POST', body: JSON.stringify(body) }),
  deleteProvider: (id: string) =>
    apiFetch<{ ok: boolean }>(`/providers/${encodeURIComponent(id)}`, { method: 'DELETE' }),
  syncProvider: (id: string) =>
    apiFetch<{
      provider: ProviderView;
      state: ShardXCachedState;
      report: { imported: number; updated: number; expired: number; total_active: number };
    }>(`/providers/${encodeURIComponent(id)}/sync`, { method: 'POST' }),
  setShardXDelNp: (proxyId: string, value: boolean) =>
    apiFetch<{ ok: boolean; del_np: boolean; message: string }>(
      `/proxies/${encodeURIComponent(proxyId)}/shardx/del-np`,
      { method: 'POST', body: JSON.stringify({ value }) }
    ),
  setShardXSignature: (proxyId: string, signature: string) =>
    apiFetch<{ ok: boolean; signature: string; message: string }>(
      `/proxies/${encodeURIComponent(proxyId)}/shardx/signature`,
      { method: 'POST', body: JSON.stringify({ signature }) }
    ),
  setShardXOrderAutoRenewal: (providerId: string, orderId: number, auto_renewal: boolean) =>
    apiFetch<{ ok: boolean; auto_renewal: boolean; message: string }>(
      `/providers/${encodeURIComponent(providerId)}/shardx/orders/${orderId}/auto-renewal`,
      { method: 'POST', body: JSON.stringify({ auto_renewal }) }
    ),
  renewShardXOrder: (providerId: string, orderId: number) =>
    apiFetch<{ ok: boolean; message: string }>(
      `/providers/${encodeURIComponent(providerId)}/shardx/orders/${orderId}/renew`,
      { method: 'POST' }
    ),

  // App Settings (locale sync with Windows tray)
  getLocale: () => apiFetch<{ locale: 'en' | 'ru' }>('/settings/locale'),
  setLocale: (locale: 'en' | 'ru') =>
    apiFetch<{ locale: 'en' | 'ru' }>('/settings/locale', {
      method: 'PUT',
      body: JSON.stringify({ locale }),
    }),

  // Standard cross-project version & release endpoints (VER-05, UPD-01)
  getVersion: () => rootFetch<VersionResponse>('/api/version'),
  getLatestRelease: () => rootFetch<ReleaseManifest>('/api/releases/latest'),
};
