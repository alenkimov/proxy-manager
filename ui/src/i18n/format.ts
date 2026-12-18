import type { Locale, TranslateFn } from './index.ts';

const dateTimeFormatters = new Map<Locale, Intl.DateTimeFormat>();
const dateFormatters = new Map<Locale, Intl.DateTimeFormat>();
const timeFormatters = new Map<Locale, Intl.DateTimeFormat>();
const regionDisplayNames = new Map<Locale, Intl.DisplayNames | null>();

function bcp47(locale: Locale): string {
  return locale === 'ru' ? 'ru-RU' : 'en-US';
}

function getDateTimeFormatter(locale: Locale): Intl.DateTimeFormat {
  let fmt = dateTimeFormatters.get(locale);
  if (!fmt) {
    fmt = new Intl.DateTimeFormat(bcp47(locale), {
      year: 'numeric',
      month: '2-digit',
      day: '2-digit',
      hour: '2-digit',
      minute: '2-digit',
      second: '2-digit',
    });
    dateTimeFormatters.set(locale, fmt);
  }
  return fmt;
}

function getDateFormatter(locale: Locale): Intl.DateTimeFormat {
  let fmt = dateFormatters.get(locale);
  if (!fmt) {
    fmt = new Intl.DateTimeFormat(bcp47(locale), {
      year: 'numeric',
      month: '2-digit',
      day: '2-digit',
    });
    dateFormatters.set(locale, fmt);
  }
  return fmt;
}

function getTimeFormatter(locale: Locale): Intl.DateTimeFormat {
  let fmt = timeFormatters.get(locale);
  if (!fmt) {
    fmt = new Intl.DateTimeFormat(bcp47(locale), {
      hour: '2-digit',
      minute: '2-digit',
      second: '2-digit',
    });
    timeFormatters.set(locale, fmt);
  }
  return fmt;
}

export function formatDateTime(iso: string, locale: Locale): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return getDateTimeFormatter(locale).format(d);
}

export function formatDate(iso: string, locale: Locale): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return getDateFormatter(locale).format(d);
}

export function formatTime(iso: string, locale: Locale): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return getTimeFormatter(locale).format(d);
}

export function formatCountryName(
  code: string | null | undefined,
  fallbackName: string | null | undefined,
  locale: Locale
): string | null {
  if (!code) return fallbackName ?? null;
  const upper = code.trim().toUpperCase();
  if (!/^[A-Z]{2}$/.test(upper)) return fallbackName ?? upper;
  let dn = regionDisplayNames.get(locale);
  if (dn === undefined) {
    try {
      dn =
        typeof Intl !== 'undefined' && typeof Intl.DisplayNames === 'function'
          ? new Intl.DisplayNames([bcp47(locale)], { type: 'region' })
          : null;
    } catch {
      dn = null;
    }
    regionDisplayNames.set(locale, dn);
  }
  try {
    const resolved = dn?.of(upper);
    if (resolved && resolved !== upper) return resolved;
  } catch {
    // ignore
  }
  return fallbackName ?? null;
}

export function formatExpiry(iso: string | null, t: TranslateFn, nowMs = Date.now()): string {
  if (!iso) return '—';
  const diffMs = new Date(iso).getTime() - nowMs;
  const hrs = Math.round(diffMs / 3_600_000);
  if (hrs < 0) return t('time.expired');
  if (hrs < 48) return t('time.hoursShort', { count: hrs });
  return t('time.daysShort', { count: Math.round(hrs / 24) });
}

export function formatBytes(bytes: number, t: TranslateFn): string {
  if (bytes < 1024) return `${bytes}${t('unit.bytes')}`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)}${t('unit.kb')}`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)}${t('unit.mb')}`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)}${t('unit.gb')}`;
}

export function formatGb(bytes: number, t: TranslateFn): string {
  if (bytes <= 0) return `0 ${t('unit.gbFull')}`;
  const gb = bytes / 1_073_741_824;
  if (gb < 1) return `${(bytes / 1_048_576).toFixed(0)} ${t('unit.mbFull')}`;
  return `${gb.toFixed(2)} ${t('unit.gbFull')}`;
}

export function formatShardXResType(raw: string, t: TranslateFn): string {
  const norm = raw.trim().toLowerCase();
  if (norm === 'standart' || norm === 'standard') return t('providers.resType.standard');
  if (norm === 'premium') return t('providers.resType.premium');
  if (norm === 'unlimited') return t('providers.resType.unlimited');
  return raw;
}

export function formatShardXCycle(raw: string, t: TranslateFn): string {
  const norm = raw.trim().toLowerCase();
  if (norm === 'monthly' || norm === 'month' || norm === '1 month') {
    return t('providers.cycle.monthly');
  }
  if (norm === 'quarterly' || norm === '3 months') return t('providers.cycle.quarterly');
  if (norm === 'weekly' || norm === 'week') return t('providers.cycle.weekly');
  if (norm === 'daily' || norm === 'day') return t('providers.cycle.daily');
  if (norm === 'yearly' || norm === 'annual' || norm === '1 year') {
    return t('providers.cycle.yearly');
  }
  return raw;
}
