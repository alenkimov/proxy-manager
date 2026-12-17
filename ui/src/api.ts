import type {
  AlertView,
  CheckTier,
  EventLogEntry,
  FeedsStatus,
  ImportPreviewItem,
  ProjectView,
  ProxyKind,
  ProxyProtocol,
  ProxyView,
  RevealedProxySecret,
  SlotView,
  SummaryResponse,
  SwapPreviewItem,
} from './types';

async function apiFetch<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(`/api/v1${path}`, {
    headers: { 'Content-Type': 'application/json', ...(init?.headers ?? {}) },
    ...init,
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) {
    throw new Error(data?.error || `HTTP ${res.status}`);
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
    isolation_mode: 'shared_by_domain' | 'exclusive_proxy';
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
  listActivity: (limit = 100) => apiFetch<{ events: EventLogEntry[] }>(`/activity?limit=${limit}`),
  refreshFeeds: () => apiFetch<FeedsStatus>('/feeds/refresh', { method: 'POST' }),
};
