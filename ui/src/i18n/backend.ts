import type { AlertView, EventLogEntry, ProxyView } from '../types.ts';
import type { TranslateFn, TranslatePluralFn } from './index.ts';
import { LEGACY_RU_ALERT_PATTERNS, LEGACY_RU_ERROR_PATTERNS } from './ru.ts';

export class ApiClientError extends Error {
  readonly code?: string;
  readonly params?: Record<string, unknown>;
  readonly status?: number;

  constructor(
    message: string,
    opts?: { code?: string; params?: Record<string, unknown>; status?: number }
  ) {
    super(message);
    this.name = 'ApiClientError';
    this.code = opts?.code;
    this.params = opts?.params;
    this.status = opts?.status;
  }
}

function prettyCode(code: string): string {
  return code.replace(/^http_/i, 'HTTP ');
}

function localizeReason(raw: string, t: TranslateFn): string {
  switch (raw.trim().toLowerCase()) {
    case 'manual_ban':
      return t('reason.manual_ban');
    case 'manual_hot_swap':
      return t('reason.manual_hot_swap');
    case 'bot_requested_swap':
      return t('reason.bot_requested_swap');
    default:
      return raw;
  }
}

function strParam(params: Record<string, unknown> | undefined, key: string, fallback = ''): string {
  const val = params?.[key];
  if (val == null) return fallback;
  return String(val);
}

function numParam(params: Record<string, unknown> | undefined, key: string, fallback = 0): number {
  const val = params?.[key];
  const n = Number(val);
  return Number.isFinite(n) ? n : fallback;
}

function alertHint(kind: string, t: TranslateFn): string | null {
  switch (kind) {
    case 'domain_banned':
      return t('alertHint.domain_banned');
    case 'payment_required':
      return t('alertHint.payment_required');
    case 'low_balance':
      return t('alertHint.low_balance');
    default:
      return null;
  }
}

export interface AlertLike {
  kind: string;
  proxy_id?: string | null;
  message: string;
  message_code?: string | null;
  message_params?: Record<string, unknown> | null;
}

export function localizeAlert(
  alert: AlertLike,
  t: TranslateFn,
  proxy?: Pick<ProxyView, 'host' | 'port'>
): { title: string; hint: string | null } {
  const hint = alertHint(alert.kind, t);
  const proxyDisplay = proxy ? `${proxy.host}:${proxy.port}` : null;
  const resolveProxy = (raw: string) =>
    proxyDisplay && alert.proxy_id && raw === alert.proxy_id ? proxyDisplay : raw;

  // 1. Structured metadata emitted by backend (primary path).
  const code = alert.message_code;
  const p = alert.message_params ?? undefined;
  if (code) {
    switch (code) {
      case 'alert.domain_banned_manual_ttl':
        return {
          title: t('alertMsg.domain_banned_manual_ttl', {
            proxy: resolveProxy(strParam(p, 'proxy')),
            minutes: numParam(p, 'minutes', 15),
            domain: strParam(p, 'domain'),
            reason: localizeReason(strParam(p, 'reason'), t),
          }),
          hint,
        };
      case 'alert.domain_banned_manual':
        return {
          title: t('alertMsg.domain_banned_manual', {
            proxy: resolveProxy(strParam(p, 'proxy')),
            domain: strParam(p, 'domain'),
            reason: localizeReason(strParam(p, 'reason'), t),
          }),
          hint,
        };
      case 'alert.domain_banned_auto':
        return {
          title: t('alertMsg.domain_banned_auto', {
            proxy: resolveProxy(strParam(p, 'proxy')),
            streak: numParam(p, 'streak', 3),
            code: prettyCode(strParam(p, 'code')),
            domain: strParam(p, 'domain'),
            minutes: numParam(p, 'minutes', 15),
          }),
          hint,
        };
      case 'alert.payment_required_telemetry':
        return {
          title: t('alertMsg.payment_required_telemetry', {
            proxy: resolveProxy(strParam(p, 'proxy')),
          }),
          hint,
        };
      case 'alert.payment_required_connect':
        return {
          title: t('alertMsg.payment_required_connect', {
            proxy: resolveProxy(strParam(p, 'proxy')),
          }),
          hint,
        };
      case 'alert.payment_required_check':
        return {
          title: t('alertMsg.payment_required_check', {
            label: strParam(p, 'label'),
          }),
          hint,
        };
      case 'alert.proxy_expired':
        return {
          title: t('alertMsg.proxy_expired', {
            proxy: resolveProxy(strParam(p, 'proxy')),
          }),
          hint,
        };
      case 'alert.proxy_expiring_soon':
        return {
          title: t('alertMsg.proxy_expiring_soon', {
            proxy: resolveProxy(strParam(p, 'proxy')),
            hours: numParam(p, 'hours', 1),
          }),
          hint,
        };
      case 'alert.provider_proxy_inactive':
        return {
          title: t('alertMsg.provider_proxy_inactive', {
            label: strParam(p, 'label'),
            proxy: resolveProxy(strParam(p, 'proxy')),
          }),
          hint,
        };
      case 'alert.low_balance_shardx':
        return {
          title: t('alertMsg.low_balance_shardx', {
            email: strParam(p, 'email'),
            balance: strParam(p, 'balance'),
            required: strParam(p, 'required'),
          }),
          hint,
        };
      case 'alert.domain_collision':
        return {
          title: t('alertMsg.domain_collision', {
            slot_id: strParam(p, 'slot_id') || '—',
            domain: strParam(p, 'domain'),
            proxy: resolveProxy(strParam(p, 'proxy')),
          }),
          hint,
        };
    }
  }

  // 2. Bidirectional fallback for legacy SQLite alerts (EN and RU rows created before migration 0003).
  const msg = alert.message;

  const legacyBanEn = msg.match(
    /^Proxy\s+\S+\s+auto-banned on\s+(\S+)\s+after streak=(\d+)\s+\(([^)]+)\)/i
  );
  if (legacyBanEn) {
    return {
      title: t('alertMsg.domain_banned_legacy', {
        domain: legacyBanEn[1],
        streak: Number(legacyBanEn[2]),
        code: prettyCode(legacyBanEn[3]),
      }),
      hint,
    };
  }

  const autoBanRu = msg.match(LEGACY_RU_ALERT_PATTERNS.domainBannedAuto);
  if (autoBanRu) {
    return {
      title: t('alertMsg.domain_banned_auto', {
        proxy: resolveProxy(autoBanRu[1]),
        streak: Number(autoBanRu[2]),
        code: prettyCode(autoBanRu[3]),
        domain: autoBanRu[4],
        minutes: Number(autoBanRu[5]),
      }),
      hint,
    };
  }

  const autoBanEn = msg.match(
    /^(\S+)\s+received\s+(\d+)[x×]\s+(\S+)\s+from\s+(\S+)\s+—\s+paused for\s+(\d+)\s+min/i
  );
  if (autoBanEn) {
    return {
      title: t('alertMsg.domain_banned_auto', {
        proxy: resolveProxy(autoBanEn[1]),
        streak: Number(autoBanEn[2]),
        code: prettyCode(autoBanEn[3]),
        domain: autoBanEn[4],
        minutes: Number(autoBanEn[5]),
      }),
      hint,
    };
  }

  const manualBanRu = msg.match(LEGACY_RU_ALERT_PATTERNS.domainBannedManual);
  if (manualBanRu) {
    const [, rawProxy, mins, domain, reason] = manualBanRu;
    const localizedReason = localizeReason(reason, t);
    return {
      title: mins
        ? t('alertMsg.domain_banned_manual_ttl', {
            proxy: resolveProxy(rawProxy),
            minutes: Number(mins),
            domain,
            reason: localizedReason,
          })
        : t('alertMsg.domain_banned_manual', {
            proxy: resolveProxy(rawProxy),
            domain,
            reason: localizedReason,
          }),
      hint,
    };
  }

  const manualBanEn = msg.match(
    /^(\S+)\s+paused(?:\s+for\s+(\d+)\s+min)?\s+on\s+(\S+)\s+\(([^)]+)\)/i
  );
  if (manualBanEn) {
    const [, rawProxy, mins, domain, reason] = manualBanEn;
    const localizedReason = localizeReason(reason, t);
    return {
      title: mins
        ? t('alertMsg.domain_banned_manual_ttl', {
            proxy: resolveProxy(rawProxy),
            minutes: Number(mins),
            domain,
            reason: localizedReason,
          })
        : t('alertMsg.domain_banned_manual', {
            proxy: resolveProxy(rawProxy),
            domain,
            reason: localizedReason,
          }),
      hint,
    };
  }

  const payRu = msg.match(LEGACY_RU_ALERT_PATTERNS.paymentRequiredTelemetry);
  if (payRu) {
    return {
      title: t('alertMsg.payment_required_telemetry', { proxy: resolveProxy(payRu[1]) }),
      hint,
    };
  }

  const payEn = msg.match(/^(\S+)\s+returned HTTP 402/i);
  if (payEn) {
    return {
      title: t('alertMsg.payment_required_telemetry', { proxy: resolveProxy(payEn[1]) }),
      hint,
    };
  }

  const payConnect = msg.match(/^Upstream\s+(\S+)\s+rejected CONNECT with 402/i);
  if (payConnect) {
    return {
      title: t('alertMsg.payment_required_connect', { proxy: resolveProxy(payConnect[1]) }),
      hint,
    };
  }

  const payCheck = msg.match(/^Check detected HTTP 402 on proxy '([^']+)'/i);
  if (payCheck) {
    return {
      title: t('alertMsg.payment_required_check', { label: payCheck[1] }),
      hint,
    };
  }

  const expRu = msg.match(LEGACY_RU_ALERT_PATTERNS.proxyExpired);
  if (expRu) {
    return {
      title: t('alertMsg.proxy_expired', { proxy: resolveProxy(expRu[1]) }),
      hint,
    };
  }

  const expEn = msg.match(/^Proxy\s+(\S+)\s+has expired/i);
  if (expEn) {
    return {
      title: t('alertMsg.proxy_expired', { proxy: resolveProxy(expEn[1]) }),
      hint,
    };
  }

  const expSoonRu = msg.match(LEGACY_RU_ALERT_PATTERNS.proxyExpiringSoon);
  if (expSoonRu) {
    return {
      title: t('alertMsg.proxy_expiring_soon', {
        proxy: resolveProxy(expSoonRu[1]),
        hours: Number(expSoonRu[2]),
      }),
      hint,
    };
  }

  const expSoonEn = msg.match(/^Proxy\s+(\S+)\s+expires in\s+~?(\d+)h/i);
  if (expSoonEn) {
    return {
      title: t('alertMsg.proxy_expiring_soon', {
        proxy: resolveProxy(expSoonEn[1]),
        hours: Number(expSoonEn[2]),
      }),
      hint,
    };
  }

  const lowBalRu = msg.match(LEGACY_RU_ALERT_PATTERNS.lowBalanceShardx);
  if (lowBalRu) {
    return {
      title: t('alertMsg.low_balance_shardx', {
        email: lowBalRu[1],
        balance: lowBalRu[2],
        required: lowBalRu[3],
      }),
      hint,
    };
  }

  const lowBalEn = msg.match(
    /^ShardX\s+\(([^)]+)\):\s+balance\s+\$([0-9.]+)\s+is below upcoming 72h renewals\s+\(\$([0-9.]+)\)/i
  );
  if (lowBalEn) {
    return {
      title: t('alertMsg.low_balance_shardx', {
        email: lowBalEn[1],
        balance: lowBalEn[2],
        required: lowBalEn[3],
      }),
      hint,
    };
  }

  const provInactive = msg.match(
    /^Provider proxy '([^']+)' \(([^)]+)\) is no longer active at provider/i
  );
  if (provInactive) {
    return {
      title: t('alertMsg.provider_proxy_inactive', {
        label: provInactive[1],
        proxy: resolveProxy(provInactive[2]),
      }),
      hint,
    };
  }

  const collision = msg.match(
    /^Runtime domain collision detected: slot\s+(?:Some\("([^"]+)"\)|None|(\S+))\s+accessed exclusive domain '([^']+)' on shared proxy\s+(\S+)/i
  );
  if (collision) {
    return {
      title: t('alertMsg.domain_collision', {
        slot_id: collision[1] ?? collision[2] ?? '—',
        domain: collision[3],
        proxy: resolveProxy(collision[4]),
      }),
      hint,
    };
  }

  const cleanMsg =
    proxyDisplay && alert.proxy_id
      ? msg.replace(alert.proxy_id, proxyDisplay)
      : msg;
  return { title: cleanMsg, hint };
}

export function localizeEventType(eventType: string, t: TranslateFn): string {
  switch (eventType) {
    case 'proxies_imported':
      return t('eventType.proxies_imported');
    case 'secret_revealed':
      return t('eventType.secret_revealed');
    case 'provider_synced':
      return t('eventType.provider_synced');
    case 'slot_created':
      return t('eventType.slot_created');
    case 'slot_swapped':
      return t('eventType.slot_swapped');
    case 'slot_evacuated':
      return t('eventType.slot_evacuated');
    case 'domain_banned':
      return t('eventType.domain_banned');
    case 'domain_unbanned':
      return t('eventType.domain_unbanned');
    case 'domain_override_applied':
      return t('eventType.domain_override_applied');
    case 'proxy_rotated':
      return t('eventType.proxy_rotated');
    case 'shardx_del_np':
      return t('eventType.shardx_del_np');
    case 'shardx_p0f_signature':
      return t('eventType.shardx_p0f_signature');
    default:
      return eventType;
  }
}

function cleanRustOption(raw: string): string {
  const m = raw.match(/^Some\("(.+)"\)$/);
  if (m) return m[1];
  if (raw === 'None') return '—';
  return raw;
}

export function localizeEventDetail(
  ev: EventLogEntry,
  t: TranslateFn,
  tp: TranslatePluralFn
): string {
  const d = ev.detail;

  if (ev.event_type === 'proxies_imported') {
    const m = d.match(/^Imported (\d+) proxies \((\d+) updated, (\d+) duplicates\)$/);
    if (m) {
      return tp('eventDetail.proxies_imported', Number(m[1]), {
        updated: Number(m[2]),
        duplicates: Number(m[3]),
      });
    }
  }

  if (ev.event_type === 'secret_revealed') {
    return t('eventDetail.secret_revealed');
  }

  if (ev.event_type === 'provider_synced') {
    const m = d.match(/^Synced provider (.+?): (\d+) imported, (\d+) updated, (\d+) expired$/);
    if (m) {
      return t('eventDetail.provider_synced', {
        provider: m[1],
        imported: Number(m[2]),
        updated: Number(m[3]),
        expired: Number(m[4]),
      });
    }
  }

  if (ev.event_type === 'slot_created') {
    const m = d.match(/^Assigned slot '([^']*)' \(([^)]+)\) -> (.+)$/);
    if (m) {
      return t('eventDetail.slot_created', {
        label: m[1],
        identity: m[2],
        proxy: cleanRustOption(m[3]),
      });
    }
  }

  if (ev.event_type === 'slot_swapped') {
    const m = d.match(/^Hot-swapped slot '([^']*)' from (.+?) -> (\S+) \(([^)]+)\)$/);
    if (m) {
      return t('eventDetail.slot_swapped', {
        label: m[1],
        old: cleanRustOption(m[2]),
        next: m[3],
        reason: localizeReason(m[4], t),
      });
    }
  }

  if (ev.event_type === 'slot_evacuated') {
    const m = d.match(/^1-click evacuated from (\S+) -> (\S+)$/);
    if (m) {
      return t('eventDetail.slot_evacuated', { old: m[1], next: m[2] });
    }
  }

  if (ev.event_type === 'domain_unbanned' && d === 'Manually unbanned') {
    return t('eventDetail.domain_unbanned');
  }

  if (ev.event_type === 'domain_banned' && d === 'manual_ban') {
    return t('eventDetail.domain_banned_manual');
  }

  if (ev.event_type === 'domain_override_applied') {
    const m = d.match(
      /^Routed (\S+) for slot '([^']*)' to (\S+) \(keeping primary (\S+) for other domains\)$/
    );
    if (m) {
      return t('eventDetail.domain_override_applied', {
        domain: m[1],
        label: m[2],
        backup: m[3],
        primary: m[4],
      });
    }
  }

  if (ev.event_type === 'proxy_rotated') {
    const m = d.match(
      /^Mobile IP rotated: (.+?) -> (.+?) \(changed=(true|false), polls=(\d+)\)$/
    );
    if (m) {
      return t('eventDetail.proxy_rotated', {
        before: cleanRustOption(m[1]),
        after: cleanRustOption(m[2]),
        changed: m[3] === 'true' ? t('common.yes') : t('common.no'),
        polls: Number(m[4]),
      });
    }
  }

  if (ev.event_type === 'shardx_del_np') {
    const m = d.match(/^ShardX order #(\d+) IP (\S+): del_np=(true|false)/);
    if (m) {
      return t('eventDetail.shardx_del_np', {
        order: m[1],
        host: m[2],
        value: m[3] === 'true' ? t('common.on') : t('common.off'),
      });
    }
  }

  if (ev.event_type === 'shardx_p0f_signature') {
    const m = d.match(/^ShardX order #(\d+) IP (\S+): p0f signature=([^()]+?)(?:\s*\(|$)/);
    if (m) {
      return t('eventDetail.shardx_p0f_signature', {
        order: m[1],
        host: m[2],
        sig: m[3].trim(),
      });
    }
  }

  return d;
}

export function localizeApiError(err: unknown, t: TranslateFn): string {
  if (err instanceof ApiClientError && err.code) {
    const p = err.params;
    switch (err.code) {
      case 'err.proxy_not_found':
        return t('err.proxy_not_found');
      case 'err.slot_not_found':
        return t('err.slot_not_found');
      case 'err.provider_not_found':
        return t('err.provider_not_found');
      case 'err.project_slug_exists':
        return t('err.project_slug_exists');
      case 'err.direct_lease_disabled':
        return t('err.direct_lease_disabled');
      case 'err.slot_no_proxy':
        return t('err.slot_no_proxy');
      case 'err.telemetry_shutting_down':
        return t('err.telemetry_shutting_down');
      case 'err.shardx_verify_failed':
        return t('err.shardx_verify_failed', { detail: strParam(p, 'detail') });
      case 'err.shardx_key_required':
        return t('err.shardx_key_required');
      case 'err.proxy_not_shardx':
        return t('err.proxy_not_shardx');
      case 'err.shardx_order_id_missing':
        return t('err.shardx_order_id_missing');
      case 'err.shardx_key_not_found':
        return t('err.shardx_key_not_found');
      case 'err.invalid_locale':
        return t('err.invalid_locale');
    }
  }

  const msg = err instanceof Error ? err.message : String(err);

  if (msg === 'proxy not found' || /^proxy \S+ not found$/i.test(msg)) {
    return t('err.proxy_not_found');
  }
  if (msg === 'slot not found' || /^slot '[^']+' not found$/i.test(msg)) {
    return t('err.slot_not_found');
  }
  if (msg === 'provider not found' || /^provider '[^']+' not found$/i.test(msg)) {
    return t('err.provider_not_found');
  }
  if (msg === 'project with this slug already exists') return t('err.project_slug_exists');
  if (msg.startsWith('direct credential lease is disabled for this project')) {
    return t('err.direct_lease_disabled');
  }
  if (msg === 'slot has no assigned proxy') return t('err.slot_no_proxy');
  if (msg === 'telemetry worker shutting down') return t('err.telemetry_shutting_down');
  if (
    msg === 'ShardX API key is required' ||
    msg === 'ShardX API key cannot be empty' ||
    LEGACY_RU_ERROR_PATTERNS.shardxKeyRequired.test(msg)
  ) {
    return t('err.shardx_key_required');
  }
  if (
    msg === 'This proxy is not linked to a ShardX provider' ||
    LEGACY_RU_ERROR_PATTERNS.proxyNotShardx.test(msg)
  ) {
    return t('err.proxy_not_shardx');
  }
  if (
    msg === 'Proxy is missing a ShardX order_id' ||
    LEGACY_RU_ERROR_PATTERNS.shardxOrderIdMissing.test(msg)
  ) {
    return t('err.shardx_order_id_missing');
  }
  if (
    msg === 'ShardX API key not found' ||
    msg === 'ShardX API key is not configured' ||
    LEGACY_RU_ERROR_PATTERNS.shardxKeyNotFound.test(msg)
  ) {
    return t('err.shardx_key_not_found');
  }

  const verifyRu = msg.match(LEGACY_RU_ERROR_PATTERNS.shardxVerifyFailed);
  if (verifyRu) return t('err.shardx_verify_failed', { detail: verifyRu[1] });
  const verifyEn = msg.match(/^Failed to verify ShardX API key:\s*(.+)$/i);
  if (verifyEn) return t('err.shardx_verify_failed', { detail: verifyEn[1] });

  const projNotFound = msg.match(/^project '([^']+)' not found$/i);
  if (projNotFound) return t('err.project_not_found', { slug: projNotFound[1] });
  if (msg === 'project not found for slot') return t('err.slot_project_not_found');

  const prefProxy = msg.match(/^preferred proxy '([^']+)' not found or not active$/i);
  if (prefProxy) return t('err.preferred_proxy_unavailable', { proxy: prefProxy[1] });

  const targetProxy = msg.match(/^target proxy '([^']+)' not found$/i);
  if (targetProxy) return t('err.target_proxy_not_found', { proxy: targetProxy[1] });

  const notShardx = msg.match(/^provider '([^']+)' is not a ShardX provider$/i);
  if (notShardx) return t('err.provider_not_shardx', { name: notShardx[1] });

  const noRepl = msg.match(/^no eligible replacement proxy available for slot (\S+)$/i);
  if (noRepl) return t('err.no_eligible_replacement', { slot: noRepl[1] });

  if (msg.startsWith('project slug must be non-empty')) {
    return t('err.invalid_project_slug');
  }
  if (msg === 'provider name must not be empty') {
    return t('err.empty_provider_name');
  }

  const cooldown = msg.match(/^rotation cooldown active \((\d+)s remaining\)$/i);
  if (cooldown) return t('err.rotation_cooldown', { seconds: Number(cooldown[1]) });

  if (/^proxy \S+ has no rotation_url configured$/i.test(msg)) {
    return t('err.no_rotation_url');
  }

  const badScheme = msg.match(/^rotation URL scheme '([^']*)' is not allowed/i);
  if (badScheme) return t('err.rotation_invalid_scheme', { scheme: badScheme[1] });

  if (msg === 'rotation URL missing host') return t('err.rotation_missing_host');

  const unresolved = msg.match(/^rotation URL host '([^']+)' did not resolve$/i);
  if (unresolved) return t('err.rotation_host_unresolved', { host: unresolved[1] });

  const webhookHttp = msg.match(/^rotation webhook returned HTTP (\d+)$/i);
  if (webhookHttp) return t('err.rotation_webhook_http', { status: webhookHttp[1] });

  const ssrf = msg.match(/^SSRF blocked: rotation URL resolves to forbidden address (\S+)$/i);
  if (ssrf) return t('err.ssrf_blocked', { ip: ssrf[1] });

  const sxHttp = msg.match(/^ShardX API HTTP (\d+):\s*(.+)$/i);
  if (sxHttp) return t('err.shardx_api_http', { status: sxHttp[1], detail: sxHttp[2] });

  return msg;
}

export function localizeSwapError(error: string | null | undefined, t: TranslateFn): string {
  if (!error) return '';
  if (error === 'No eligible backup proxy matches tags/limits') {
    return t('err.swap_no_eligible_backup');
  }
  return error;
}

export type { AlertView };
