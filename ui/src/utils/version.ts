export type CalVerTuple = readonly [number, number, number];

const CALVER_RE = /^v?(\d{4})\.([1-9]\d?)\.(\d+)$/;

export function parseCalVer(raw: string): CalVerTuple | null {
  const m = CALVER_RE.exec(raw.trim());
  if (!m) return null;
  const year = Number(m[1]);
  const month = Number(m[2]);
  const release = Number(m[3]);
  if (month < 1 || month > 12) return null;
  return [year, month, release];
}

/**
 * Numeric CalVer comparison (VER-08): never compares version strings lexicographically.
 * Returns -1 if a < b, 0 if equal, 1 if a > b.
 */
export function compareCalVer(a: string, b: string): -1 | 0 | 1 {
  const pa = parseCalVer(a);
  const pb = parseCalVer(b);
  if (!pa || !pb) return 0;
  for (let i = 0; i < 3; i++) {
    if (pa[i] < pb[i]) return -1;
    if (pa[i] > pb[i]) return 1;
  }
  return 0;
}

export function isUpdateAvailable(current: string, latest: string): boolean {
  return compareCalVer(latest, current) > 0;
}

export interface UpdatePreferences {
  skippedVersion: string | null;
  snoozeUntilMs: number | null;
  lastCheckedAtMs: number | null;
}

export const UPDATE_STORAGE_KEYS = {
  skippedVersion: 'pm_update_skipped_version',
  snoozeUntil: 'pm_update_snooze_until',
  lastCheckedAt: 'pm_update_last_checked_at',
} as const;

export const AUTO_CHECK_INTERVAL_MS = 6 * 60 * 60 * 1000;
export const SNOOZE_DURATION_MS = 24 * 60 * 60 * 1000;

export function shouldShowUpdateDialog(params: {
  currentVersion: string;
  latestVersion: string;
  urgency: 'silent' | 'normal' | 'critical';
  minSupportedVersion?: string | null;
  skippedVersion: string | null;
  snoozeUntilMs: number | null;
  nowMs: number;
  manual: boolean;
}): { show: boolean; critical: boolean } {
  if (!isUpdateAvailable(params.currentVersion, params.latestVersion)) {
    return { show: false, critical: false };
  }

  const belowMin =
    Boolean(params.minSupportedVersion) &&
    compareCalVer(params.currentVersion, params.minSupportedVersion!) < 0;
  const critical = params.urgency === 'critical' || belowMin;

  if (critical) {
    return { show: true, critical: true };
  }

  if (params.manual) {
    return { show: true, critical: false };
  }

  if (params.urgency === 'silent') {
    return { show: false, critical: false };
  }

  if (
    params.skippedVersion &&
    compareCalVer(params.latestVersion, params.skippedVersion) <= 0
  ) {
    return { show: false, critical: false };
  }

  if (params.snoozeUntilMs != null && params.nowMs < params.snoozeUntilMs) {
    return { show: false, critical: false };
  }

  return { show: true, critical: false };
}
