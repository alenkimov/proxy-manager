export type ProxyKind = 'static_dc' | 'static_isp' | 'residential' | 'mobile';
export type ProxyProtocol = 'http' | 'https' | 'socks5';
export type ProxyStatus =
  | 'active'
  | 'degraded'
  | 'draining'
  | 'disabled'
  | 'expired'
  | 'payment_required';
export type DomainHealthState = 'healthy' | 'degraded' | 'banned' | 'half_open';
export type IsolationMode = 'shared_by_domain' | 'exclusive_proxy' | 'shared_readonly';
export type FailoverMode = 'per_domain' | 'whole_slot';
export type CheckTier = 'tier0_liveness' | 'tier1_intel' | 'tier2_fraud' | 'tier3_domains';

export interface ProxyIntelView {
  exit_ip: string | null;
  country_code: string | null;
  country_name: string | null;
  city: string | null;
  asn: number | null;
  asn_org: string | null;
  ip_type: string | null;
  fraud_score: number | null;
  blocklist_hits: string[];
  ping_ms: number | null;
  connect_ms: number | null;
  dns_ok: boolean;
  last_error: string | null;
  checked_at: string;
}

export interface DomainHealthView {
  proxy_id: string;
  domain_key: string;
  state: DomainHealthState;
  banned_until: string | null;
  fail_streak: number;
  ewma_latency_ms: number | null;
  l4_errors_1h: number;
  l7_403_1h: number;
  l7_429_1h: number;
  l7_200_1h: number;
  last_error_code: string | null;
  updated_at: string;
}

export interface ProxyProviderMeta {
  provider_kind?: string | null;
  provider_name?: string | null;
  order_id?: number | null;
  product_name?: string | null;
  order_tag?: string | null;
  auto_renewal?: boolean | null;
  del_np?: boolean;
  p0f_signature?: string | null;
  http_port?: number | null;
  socks_port?: number | null;
}

export interface ShardXOrderDetail {
  order_id: number;
  product_name: string;
  cycle_name: string;
  quantity: number;
  price_paid: number;
  addons_price_paid: number;
  p0f_slots_available: number;
  p0f_slots_used: number;
  renewal_quantity: number;
  renewal_price: number;
  status: string;
  created_at: string | null;
  expires_at: string | null;
  auto_renewal: boolean | null;
  tag: string | null;
}

export interface ShardXResidentialTraffic {
  proxy_type: string;
  total_bytes: number;
  remain_bytes: number;
  spent_bytes: number;
}

export interface ShardXCachedState {
  email: string;
  wallet_balance_cents: number;
  active_orders_count: number;
  orders: ShardXOrderDetail[];
  residential: ShardXResidentialTraffic[];
  upcoming_auto_renewal_cents: number;
  synced_at: string;
}

export interface ProviderView {
  id: string;
  name: string;
  kind: string;
  has_credentials: boolean;
  preferred_protocol: ProxyProtocol;
  balance_cache: ShardXCachedState | null;
  sync_enabled: boolean;
  last_synced_at: string | null;
  proxies_count: number;
  created_at: string;
  updated_at: string;
}

export interface ProxyView {
  id: string;
  label: string;
  kind: ProxyKind;
  protocol: ProxyProtocol;
  host: string;
  port: number;
  has_auth: boolean;
  has_rotation_url: boolean;
  rotation_cooldown_sec: number;
  last_rotated_at: string | null;
  max_slots: number;
  active_slots_count: number;
  account_slots_count?: number;
  aux_slots_count?: number;
  expires_at: string | null;
  provider_id: string | null;
  provider_meta: ProxyProviderMeta | null;
  status: ProxyStatus;
  notes: string;
  bytes_in: number;
  bytes_out: number;
  tags: string[];
  intel: ProxyIntelView | null;
  domain_health: DomainHealthView[];
  created_at: string;
  updated_at: string;
}

export interface RevealedProxySecret {
  proxy_id: string;
  protocol: ProxyProtocol;
  host: string;
  port: number;
  username: string | null;
  password: string | null;
  rotation_url: string | null;
  formatted_url: string;
}

export interface ProjectView {
  id: string;
  slug: string;
  name: string;
  declared_domains: string[];
  exclusive_domains: string[];
  default_max_accounts_per_proxy: number;
  allow_direct_credentials: boolean;
  active_slots_count: number;
  created_at: string;
}

export interface SlotDomainOverrideView {
  domain_key: string;
  proxy_id: string;
  reason: string;
  created_at: string;
  expires_at: string | null;
}

export interface SlotView {
  id: string;
  project_id: string;
  project_slug: string;
  external_identity_id: string;
  label: string;
  required_tags: string[];
  target_domains: string[];
  isolation_mode: IsolationMode;
  failover_mode: FailoverMode;
  max_accounts_per_proxy_override: number | null;
  primary_proxy_id: string | null;
  primary_proxy_label: string | null;
  primary_exit_ip: string | null;
  pinned: boolean;
  domain_overrides: SlotDomainOverrideView[];
  http_proxy_url: string;
  socks5_proxy_url: string;
  created_at: string;
  updated_at: string;
}

export interface AlertView {
  id: string;
  kind: string;
  severity: 'info' | 'warning' | 'critical';
  proxy_id: string | null;
  slot_id: string | null;
  domain_key: string | null;
  message: string;
  message_code?: string | null;
  message_params?: Record<string, unknown> | null;
  acknowledged: boolean;
  created_at: string;
}

export interface EventLogEntry {
  id: string;
  event_type: string;
  proxy_id: string | null;
  slot_id: string | null;
  domain_key: string | null;
  detail: string;
  created_at: string;
}

export interface FeedsStatus {
  mmdb_city_loaded: boolean;
  mmdb_asn_loaded: boolean;
  ipsum_entries: number;
  vpn_cidrs: number;
  datacenter_cidrs: number;
  last_updated: string | null;
}

export interface DashboardSummary {
  total_proxies: number;
  active_proxies: number;
  degraded_proxies: number;
  dead_or_payment_proxies: number;
  expiring_72h_proxies: number;
  total_slots: number;
  total_projects: number;
  unacknowledged_alerts: number;
  active_tunnels: number;
  bytes_in_total: number;
  bytes_out_total: number;
  tunnels_total: number;
  preflight_failovers_total: number;
  per_tag_active: Record<string, number>;
}

export interface SummaryResponse {
  summary: DashboardSummary;
  feeds: FeedsStatus;
  proxy_bind: string;
  ui_url: string;
  locale?: 'en' | 'ru';
}

export interface CheckProgressEvent {
  proxy_id: string;
  ok: boolean;
  status: ProxyStatus;
  connect_ms: number | null;
  ping_ms: number | null;
  exit_ip: string | null;
  country_code: string | null;
  fraud_score: number | null;
  error: string | null;
  completed: number;
  total: number;
}

export interface SwapPreviewItem {
  slot_id: string;
  project_slug: string;
  external_identity_id: string;
  label: string;
  old_proxy_id: string;
  new_proxy_id: string | null;
  new_proxy_label: string | null;
  error: string | null;
}

export interface ImportPreviewItem {
  line_number: number;
  protocol: ProxyProtocol;
  kind: ProxyKind;
  host: string;
  port: number;
  has_auth: boolean;
  has_rotation_url: boolean;
  label: string;
  tags: string[];
}

export interface VersionResponse {
  app: string;
  version: string;
  git_sha: string;
  built_at: string;
  contract_version: number;
  modules: Record<string, string>;
}

export interface ReleasePlatformAsset {
  url: string;
  sha256?: string;
  signature?: string;
  size_bytes?: number;
}

export interface ReleaseManifest {
  app: string;
  version: string;
  published_at: string;
  urgency: 'silent' | 'normal' | 'critical';
  min_supported_version?: string | null;
  title_ru?: string;
  title_en?: string;
  release_notes_ru?: string[];
  release_notes_en?: string[];
  technical_notes?: string;
  platforms?: Record<string, ReleasePlatformAsset>;
}
