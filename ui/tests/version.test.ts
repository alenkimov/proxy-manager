import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import {
  compareCalVer,
  isUpdateAvailable,
  parseCalVer,
  shouldShowUpdateDialog,
} from '../src/utils/version.ts';

describe('CalVer parsing & numeric comparison (VER-01, VER-08)', () => {
  it('parses valid CalVer without leading month zero and rejects invalid formats', () => {
    assert.deepEqual(parseCalVer('2026.12.1'), [2026, 12, 1]);
    assert.deepEqual(parseCalVer('v2027.1.0'), [2027, 1, 0]);
    assert.equal(parseCalVer('2027.01.0'), null);
    assert.equal(parseCalVer('2026.13.1'), null);
    assert.equal(parseCalVer('0.1.0'), null);
  });

  it('compares release numbers numerically rather than lexicographically', () => {
    assert.equal(compareCalVer('2026.12.10', '2026.12.2'), 1);
    assert.equal(compareCalVer('2026.12.2', '2026.12.10'), -1);
    assert.equal(compareCalVer('2027.1.0', '2026.12.99'), 1);
    assert.equal(compareCalVer('2026.12.1', '2026.12.1'), 0);
    assert.equal(isUpdateAvailable('2026.12.10', '2026.12.2'), false);
    assert.equal(isUpdateAvailable('2026.12.2', '2026.12.10'), true);
  });
});

describe('UpdateDialog gating policy (UPD-02, UPD-04, UPD-09, UPD-11)', () => {
  const now = 1_700_000_000_000;

  it('suppresses downgrades and equal versions', () => {
    assert.deepEqual(
      shouldShowUpdateDialog({
        currentVersion: '2026.12.5',
        latestVersion: '2026.12.5',
        urgency: 'normal',
        skippedVersion: null,
        snoozeUntilMs: null,
        nowMs: now,
        manual: true,
      }),
      { show: false, critical: false }
    );
  });

  it('respects skipped_version until a strictly newer release arrives', () => {
    assert.deepEqual(
      shouldShowUpdateDialog({
        currentVersion: '2026.12.1',
        latestVersion: '2026.12.2',
        urgency: 'normal',
        skippedVersion: '2026.12.2',
        snoozeUntilMs: null,
        nowMs: now,
        manual: false,
      }),
      { show: false, critical: false }
    );

    assert.deepEqual(
      shouldShowUpdateDialog({
        currentVersion: '2026.12.1',
        latestVersion: '2026.12.3',
        urgency: 'normal',
        skippedVersion: '2026.12.2',
        snoozeUntilMs: null,
        nowMs: now,
        manual: false,
      }),
      { show: true, critical: false }
    );
  });

  it('manual check ignores skipped_version and snooze_until', () => {
    assert.deepEqual(
      shouldShowUpdateDialog({
        currentVersion: '2026.12.1',
        latestVersion: '2026.12.2',
        urgency: 'normal',
        skippedVersion: '2026.12.2',
        snoozeUntilMs: now + 60_000,
        nowMs: now,
        manual: true,
      }),
      { show: true, critical: false }
    );
  });

  it('forces critical blocking dialog when below min_supported_version', () => {
    assert.deepEqual(
      shouldShowUpdateDialog({
        currentVersion: '2026.12.1',
        latestVersion: '2026.12.5',
        urgency: 'normal',
        minSupportedVersion: '2026.12.3',
        skippedVersion: '2026.12.5',
        snoozeUntilMs: now + 60_000,
        nowMs: now,
        manual: false,
      }),
      { show: true, critical: true }
    );
  });

  it('never shows modal for silent urgency on auto-check', () => {
    assert.deepEqual(
      shouldShowUpdateDialog({
        currentVersion: '2026.12.1',
        latestVersion: '2026.12.2',
        urgency: 'silent',
        skippedVersion: null,
        snoozeUntilMs: null,
        nowMs: now,
        manual: false,
      }),
      { show: false, critical: false }
    );
  });
});
