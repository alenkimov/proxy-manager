import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { describe, it } from 'node:test';
import {
  ApiClientError,
  localizeAlert,
  localizeApiError,
  localizeEventDetail,
  localizeEventType,
  localizeSwapError,
} from '../src/i18n/backend.ts';
import { en, enPrompt } from '../src/i18n/en.ts';
import {
  formatBytes,
  formatCountryName,
  formatExpiry,
  formatGb,
  formatShardXCycle,
  formatShardXResType,
} from '../src/i18n/format.ts';
import { createTranslator, selectPluralCategory } from '../src/i18n/index.ts';
import { buildIntegrationPrompt } from '../src/i18n/prompt.ts';
import { ru, ruPrompt } from '../src/i18n/ru.ts';

const CYRILLIC_RE = /[\u0400-\u04FF]/;
const PLACEHOLDER_RE = /\{([a-zA-Z0-9_]+)\}/g;

const REPO_ROOT = path.resolve(import.meta.dirname, '..', '..');

function walkFiles(dir: string): string[] {
  const out: string[] = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      out.push(...walkFiles(full));
    } else if (entry.isFile()) {
      out.push(full);
    }
  }
  return out;
}

function extractPlaceholders(str: string): string[] {
  const found = new Set<string>();
  for (const m of str.matchAll(PLACEHOLDER_RE)) {
    found.add(m[1]);
  }
  return Array.from(found).sort();
}

describe('Zero Cyrillic leak scanner', () => {
  it('finds zero Cyrillic outside ui/src/i18n/ru.ts and crates/pm-server/src/tray_i18n.rs', () => {
    const allowed = new Set([
      path.normalize(path.join(REPO_ROOT, 'ui', 'src', 'i18n', 'ru.ts')),
      path.normalize(path.join(REPO_ROOT, 'crates', 'pm-server', 'src', 'tray_i18n.rs')),
    ]);

    const targets = [
      ...walkFiles(path.join(REPO_ROOT, 'ui', 'src')),
      path.join(REPO_ROOT, 'ui', 'index.html'),
      ...walkFiles(path.join(REPO_ROOT, 'crates')),
    ];

    const leaks: string[] = [];
    for (const file of targets) {
      const norm = path.normalize(file);
      if (allowed.has(norm)) continue;
      const content = fs.readFileSync(file, 'utf8');
      if (CYRILLIC_RE.test(content)) {
        const lines = content.split('\n');
        lines.forEach((line, idx) => {
          if (CYRILLIC_RE.test(line)) {
            leaks.push(`${path.relative(REPO_ROOT, file)}:${idx + 1}: ${line.trim()}`);
          }
        });
      }
    }
    assert.deepEqual(leaks, [], `Unexpected Cyrillic found:\n${leaks.join('\n')}`);
  });
});

describe('Dictionary integrity & parity (EN ↔ RU)', () => {
  it('EN dictionary and prompt contain zero Cyrillic and zero empty values', () => {
    for (const [k, v] of Object.entries(en)) {
      if (typeof v === 'string') {
        assert.ok(v.trim().length > 0, `EN key '${k}' is empty`);
        assert.ok(!CYRILLIC_RE.test(v), `EN key '${k}' contains Cyrillic: ${v}`);
      } else {
        for (const form of ['one', 'few', 'many'] as const) {
          assert.ok(v[form].trim().length > 0, `EN plural '${k}.${form}' is empty`);
          assert.ok(!CYRILLIC_RE.test(v[form]), `EN plural '${k}.${form}' contains Cyrillic`);
        }
      }
    }
    for (const [k, v] of Object.entries(enPrompt)) {
      assert.ok(v.trim().length > 0, `enPrompt.${k} is empty`);
      assert.ok(!CYRILLIC_RE.test(v), `enPrompt.${k} contains Cyrillic`);
    }
  });

  it('RU dictionary has exact key + placeholder parity with EN and zero empty/untranslated stubs', () => {
    const enKeys = Object.keys(en).sort();
    const ruKeys = Object.keys(ru).sort();
    assert.deepEqual(ruKeys, enKeys);

    // Approved technical tokens/labels that remain identical in both languages.
    const allowedIdentical = new Set([
      'ipType.isp',
      'proxies.filterDead',
      'proxies.group.asn',
      'proxies.sortShort.proxy',
      'proxies.footerAsns',
      'proxies.tier3Placeholder',
      'inspector.btnHotSwap',
      'inspector.lblExitIp',
      'inspector.secShardX',
      'inspector.btnUrl',
      'providers.shardxTitle',
      'providers.lblMmdb',
      'eventType.shardx_del_np',
    ]);

    const ruRecord = ru as Record<string, string | { one: string; few: string; many: string }>;
    for (const [k, enVal] of Object.entries(en)) {
      const ruVal = ruRecord[k];
      assert.ok(ruVal !== undefined, `Missing RU key '${k}'`);
      if (typeof enVal === 'string') {
        assert.equal(typeof ruVal, 'string', `Type mismatch on '${k}'`);
        const ruStr = ruVal as string;
        assert.ok(ruStr.trim().length > 0, `RU key '${k}' is empty`);
        assert.deepEqual(
          extractPlaceholders(ruStr),
          extractPlaceholders(enVal),
          `Placeholder mismatch on '${k}'`
        );
        if (!allowedIdentical.has(k) && enVal.length > 4) {
          assert.notEqual(ruStr, enVal, `RU key '${k}' appears untranslated: ${ruStr}`);
        }
      } else {
        assert.equal(typeof ruVal, 'object', `Type mismatch on plural '${k}'`);
        const ruPl = ruVal as { one: string; few: string; many: string };
        for (const form of ['one', 'few', 'many'] as const) {
          assert.ok(ruPl[form].trim().length > 0, `RU plural '${k}.${form}' is empty`);
          assert.deepEqual(
            extractPlaceholders(ruPl[form]),
            extractPlaceholders(enVal[form]),
            `Placeholder mismatch on '${k}.${form}'`
          );
        }
      }
    }

    assert.deepEqual(Object.keys(ruPrompt).sort(), Object.keys(enPrompt).sort());
    for (const [k, v] of Object.entries(ruPrompt)) {
      assert.ok(v.trim().length > 0, `ruPrompt.${k} is empty`);
      assert.ok(CYRILLIC_RE.test(v), `ruPrompt.${k} should contain Russian text`);
    }
  });

  it('contains zero unused dictionary keys across ui/src', () => {
    const srcFiles = walkFiles(path.join(REPO_ROOT, 'ui', 'src')).filter(
      (f) =>
        (f.endsWith('.ts') || f.endsWith('.tsx')) &&
        !f.endsWith(`${path.sep}en.ts`) &&
        !f.endsWith(`${path.sep}ru.ts`)
    );
    const corpus = srcFiles.map((f) => fs.readFileSync(f, 'utf8')).join('\n');
    const unused = Object.keys(en).filter(
      (k) => !corpus.includes(`'${k}'`) && !corpus.includes(`"${k}"`)
    );
    assert.deepEqual(unused, [], `Unused i18n keys found: ${unused.join(', ')}`);
  });
});

describe('Pluralization (EN & RU 1/2/5/11/21 rules)', () => {
  it('selects exact CLDR Russian and English categories', () => {
    const ruCases: Array<[number, 'one' | 'few' | 'many']> = [
      [0, 'many'],
      [1, 'one'],
      [2, 'few'],
      [3, 'few'],
      [4, 'few'],
      [5, 'many'],
      [11, 'many'],
      [12, 'many'],
      [13, 'many'],
      [14, 'many'],
      [21, 'one'],
      [22, 'few'],
      [25, 'many'],
      [101, 'one'],
      [111, 'many'],
      [112, 'many'],
      [121, 'one'],
    ];
    for (const [n, expected] of ruCases) {
      assert.equal(selectPluralCategory('ru', n), expected, `RU plural for ${n}`);
    }

    assert.equal(selectPluralCategory('en', 0), 'many');
    assert.equal(selectPluralCategory('en', 1), 'one');
    assert.equal(selectPluralCategory('en', 2), 'many');
    assert.equal(selectPluralCategory('en', 21), 'many');
  });

  it('renders natural Russian & English plural phrases', () => {
    const trRu = createTranslator('ru');
    assert.equal(trRu.tp('proxies.footerCountries', 1), '1 страна');
    assert.equal(trRu.tp('proxies.footerCountries', 2), '2 страны');
    assert.equal(trRu.tp('proxies.footerCountries', 5), '5 стран');
    assert.equal(trRu.tp('proxies.footerCountries', 11), '11 стран');
    assert.equal(trRu.tp('proxies.footerCountries', 21), '21 страна');

    assert.equal(trRu.tp('slots.summarySlots', 1), '1 слот');
    assert.equal(trRu.tp('slots.summarySlots', 2), '2 слота');
    assert.equal(trRu.tp('slots.summarySlots', 5), '5 слотов');
    assert.equal(trRu.tp('slots.summarySlots', 11), '11 слотов');
    assert.equal(trRu.tp('slots.summarySlots', 21), '21 слот');

    assert.equal(trRu.tp('health.toastDismissedAll', 1), 'Скрыто 1 уведомление');
    assert.equal(trRu.tp('health.toastDismissedAll', 2), 'Скрыто 2 уведомления');
    assert.equal(trRu.tp('health.toastDismissedAll', 5), 'Скрыто 5 уведомлений');
    assert.equal(trRu.tp('proxies.tunnelsCount', 1), '1 туннель');
    assert.equal(trRu.tp('proxies.tunnelsCount', 2), '2 туннеля');
    assert.equal(trRu.tp('proxies.tunnelsCount', 5), '5 туннелей');
    assert.equal(trRu.tp('proxies.tunnelsCount', 11), '11 туннелей');
    assert.equal(trRu.tp('proxies.tunnelsCount', 21), '21 туннель');
    assert.equal(trRu.tp('proxies.pollsCount', 1), '1 опрос');
    assert.equal(trRu.tp('proxies.pollsCount', 2), '2 опроса');
    assert.equal(trRu.tp('proxies.pollsCount', 5), '5 опросов');

    const trEn = createTranslator('en');
    assert.equal(trEn.tp('proxies.footerCountries', 1), '1 country');
    assert.equal(trEn.tp('proxies.footerCountries', 2), '2 countries');
    assert.equal(trEn.tp('proxies.footerCountries', 0), '0 countries');
    assert.equal(trEn.tp('proxies.deleteConfirmTitle', 1), 'Delete 1 proxy?');
    assert.equal(trEn.tp('proxies.deleteConfirmTitle', 5), 'Delete 5 proxies?');
    assert.equal(trEn.tp('proxies.tunnelsCount', 1), '1 tunnel');
    assert.equal(trEn.tp('proxies.tunnelsCount', 3), '3 tunnels');
    assert.equal(trEn.tp('proxies.pollsCount', 1), '1 poll');
    assert.equal(trEn.tp('proxies.pollsCount', 4), '4 polls');
  });
});

describe('Backend alerts, errors, and events localization', () => {
  const trEn = createTranslator('en');
  const trRu = createTranslator('ru');

  it('localizes structured alerts and all legacy RU/EN SQLite alert templates in both languages', () => {
    const cases = [
      // Structured code
      {
        kind: 'domain_banned',
        message: '1.2.3.4:8080 received 3x http_403 from api.target.io — paused for 15 min on this domain',
        message_code: 'alert.domain_banned_auto',
        message_params: { proxy: '1.2.3.4:8080', streak: 3, code: 'http_403', domain: 'api.target.io', minutes: 15 },
      },
      // Legacy RU auto-ban stored in SQLite
      {
        kind: 'domain_banned',
        message: '10.0.0.1:8080 получил 3× http_403 от shop.example.org — пауза на 15 мин только для этого домена (остальные сайты работают)',
      },
      // Legacy RU manual ban with TTL
      {
        kind: 'domain_banned',
        message: '10.0.0.1:8080 поставлен на паузу на 30 мин для api.example.com (manual_ban) — остальные сайты работают',
      },
      // Legacy RU manual ban without TTL
      {
        kind: 'domain_banned',
        message: '10.0.0.1:8080 поставлен на паузу для api.example.com (manual_ban) — остальные сайты работают',
      },
      // Legacy EN auto-ban
      {
        kind: 'domain_banned',
        message: 'Proxy prx_1 auto-banned on api.example.com after streak=3 (http_403)',
      },
      // Legacy RU 402
      {
        kind: 'payment_required',
        message: '10.0.0.1:8080 вернул HTTP 402 (закончилась оплата или лимит у провайдера)',
      },
      // Legacy EN 402 L4 CONNECT
      {
        kind: 'payment_required',
        proxy_id: 'prx_123',
        message: 'Upstream prx_123 rejected CONNECT with 402 Payment Required',
      },
      // Legacy EN 402 check
      {
        kind: 'payment_required',
        message: "Check detected HTTP 402 on proxy 'EU ISP #1'",
      },
      // Legacy RU expired
      {
        kind: 'expired',
        message: 'Срок действия прокси 10.0.0.1:8080 истёк',
      },
      // Legacy RU expiring soon
      {
        kind: 'expiring_soon',
        message: 'Прокси 10.0.0.1:8080 истекает через ~12 ч',
      },
      // Legacy RU ShardX low balance
      {
        kind: 'low_balance',
        message: 'ShardX (user@example.com): баланс $4.50 меньше ближайших списаний за 72ч ($12.00)',
      },
      // Provider proxy inactive
      {
        kind: 'expired',
        message: "Provider proxy 'DE-1' (10.0.0.2:8080) is no longer active at provider — swap bound slots",
      },
      // Domain collision
      {
        kind: 'domain_collision',
        message: `Runtime domain collision detected: slot Some("s_proj_1") accessed exclusive domain 'shop.example.org' on shared proxy prx_1`,
      },
    ];

    const fakeProxy = { host: '10.0.0.9', port: 9000 };
    for (const c of cases) {
      const enOut = localizeAlert(c, trEn.t, fakeProxy);
      assert.ok(enOut.title.length > 0);
      assert.ok(!CYRILLIC_RE.test(enOut.title), `EN alert leaked Cyrillic: ${enOut.title}`);
      if (enOut.hint) {
        assert.ok(!CYRILLIC_RE.test(enOut.hint), `EN alert hint leaked Cyrillic: ${enOut.hint}`);
      }

      const ruOut = localizeAlert(c, trRu.t, fakeProxy);
      assert.ok(ruOut.title.length > 0);
      assert.ok(CYRILLIC_RE.test(ruOut.title), `RU alert was not localized: ${ruOut.title}`);
    }

    // Manual ban reason token must be human-localized instead of raw snake_case.
    const manualAlert = {
      kind: 'domain_banned',
      message: '10.0.0.1:8080 paused for 15 min on shop.example.org (manual_ban) — other sites unaffected',
      message_code: 'alert.domain_banned_manual_ttl',
      message_params: { proxy: '10.0.0.1:8080', minutes: 15, domain: 'shop.example.org', reason: 'manual_ban' },
    };
    assert.ok(localizeAlert(manualAlert, trEn.t).title.includes('(manual pause)'));
    assert.ok(localizeAlert(manualAlert, trRu.t).title.includes('(ручная пауза)'));
  });

  it('localizes structured ApiClientError, anyhow errors, legacy RU errors, and swap errors', () => {
    const coded = new ApiClientError('Failed to verify ShardX API key: 401', {
      code: 'err.shardx_verify_failed',
      params: { detail: '401' },
      status: 400,
    });
    assert.equal(localizeApiError(coded, trEn.t), 'Failed to verify ShardX API key: 401');
    assert.equal(localizeApiError(coded, trRu.t), 'Не удалось проверить API-ключ ShardX: 401');

    const legacyRuErr = new Error('Этот прокси не привязан к провайдеру ShardX');
    assert.equal(
      localizeApiError(legacyRuErr, trEn.t),
      'This proxy is not linked to a ShardX provider'
    );
    assert.ok(!CYRILLIC_RE.test(localizeApiError(legacyRuErr, trEn.t)));

    const anyhowCooldown = new Error('rotation cooldown active (45s remaining)');
    assert.equal(
      localizeApiError(anyhowCooldown, trRu.t),
      'Кулдаун смены IP ещё активен (осталось 45 с)'
    );

    assert.equal(localizeApiError(new Error("slot 's_123' not found"), trRu.t), 'Слот не найден');
    assert.equal(
      localizeApiError(new Error("preferred proxy 'prx_1' not found or not active"), trRu.t),
      'Предпочтительный прокси «prx_1» не найден или не активен'
    );
    assert.equal(
      localizeApiError(new Error('rotation webhook returned HTTP 502'), trRu.t),
      'Вебхук ротации вернул HTTP 502'
    );
    assert.equal(
      localizeApiError(new Error("rotation URL scheme 'ftp' is not allowed (only http/https)"), trRu.t),
      'Схема URL ротации «ftp» не поддерживается (только http/https)'
    );

    assert.equal(
      localizeSwapError('No eligible backup proxy matches tags/limits', trRu.t),
      'Нет подходящего резервного прокси под теги и лимиты'
    );
  });

  it('localizes all 12 event types and event detail templates', () => {
    const samples = [
      { event_type: 'proxies_imported', detail: 'Imported 5 proxies (1 updated, 2 duplicates)' },
      { event_type: 'secret_revealed', detail: 'Operator explicitly revealed proxy credentials in UI/API' },
      { event_type: 'provider_synced', detail: 'Synced provider ShardX Main: 3 imported, 4 updated, 1 expired' },
      { event_type: 'slot_created', detail: `Assigned slot 'Worker 1' (tg:100) -> Some("prx_1")` },
      { event_type: 'slot_swapped', detail: `Hot-swapped slot 'Worker 1' from Some("prx_1") -> prx_2 (manual_hot_swap)` },
      { event_type: 'slot_evacuated', detail: '1-click evacuated from prx_1 -> prx_2' },
      { event_type: 'domain_banned', detail: 'manual_ban' },
      { event_type: 'domain_unbanned', detail: 'Manually unbanned' },
      { event_type: 'domain_override_applied', detail: `Routed api.example.com for slot 'W1' to prx_2 (keeping primary prx_1 for other domains)` },
      { event_type: 'proxy_rotated', detail: `Mobile IP rotated: Some("1.1.1.1") -> Some("2.2.2.2") (changed=true, polls=2)` },
      { event_type: 'shardx_del_np', detail: 'ShardX order #42 IP 1.2.3.4: del_np=true (ok)' },
      { event_type: 'shardx_p0f_signature', detail: 'ShardX order #42 IP 1.2.3.4: p0f signature=Windows 11 (ok)' },
    ];

    for (const s of samples) {
      const ev = {
        id: 'evt_1',
        proxy_id: null,
        slot_id: null,
        domain_key: null,
        created_at: new Date().toISOString(),
        ...s,
      };
      const enType = localizeEventType(ev.event_type, trEn.t);
      const enDet = localizeEventDetail(ev, trEn.t, trEn.tp);
      assert.ok(!CYRILLIC_RE.test(enType), `EN event type leaked Cyrillic: ${enType}`);
      assert.ok(!CYRILLIC_RE.test(enDet), `EN event detail leaked Cyrillic: ${enDet}`);

      const ruType = localizeEventType(ev.event_type, trRu.t);
      const ruDet = localizeEventDetail(ev, trRu.t, trRu.tp);
      assert.ok(ruType.length > 0 && ruDet.length > 0);
      assert.ok(CYRILLIC_RE.test(ruDet), `RU event detail not localized: ${ruDet}`);
    }

    const rotatedEv = {
      id: 'evt_rot',
      event_type: 'proxy_rotated',
      proxy_id: null,
      slot_id: null,
      domain_key: null,
      detail: `Mobile IP rotated: Some("1.1.1.1") -> Some("2.2.2.2") (changed=true, polls=2)`,
      created_at: new Date().toISOString(),
    };
    assert.ok(localizeEventDetail(rotatedEv, trEn.t, trEn.tp).includes('changed: yes'));
    assert.ok(localizeEventDetail(rotatedEv, trRu.t, trRu.tp).includes('изменился: да'));
  });
});

describe('AI Prompt & Formatters', () => {
  it('builds clean EN (0 Cyrillic) and RU AI integration prompts', () => {
    const enText = buildIntegrationPrompt({
      locale: 'en',
      includeTelemetry: true,
      includeMigration: false,
      localProxyBind: '127.0.0.1:1080',
      localUiUrl: 'http://127.0.0.1:8090',
      proxyPort: '1080',
      apiPort: '8090',
    });
    assert.ok(!CYRILLIC_RE.test(enText), 'EN AI prompt must contain zero Cyrillic');
    assert.ok(enText.includes('127.0.0.1:1080'));
    assert.ok(enText.includes('http://127.0.0.1:8090'));
    assert.ok(enText.includes('Dual-mode'));
    assert.ok(enText.includes('Background L7 telemetry'));

    const ruText = buildIntegrationPrompt({
      locale: 'ru',
      includeTelemetry: false,
      includeMigration: true,
      localProxyBind: '127.0.0.1:1080',
      localUiUrl: 'http://127.0.0.1:8090',
      proxyPort: '1080',
      apiPort: '8090',
    });
    assert.ok(CYRILLIC_RE.test(ruText));
    assert.ok(!ruText.includes('Фоновая L7-телеметрия'));
    assert.ok(ruText.includes('Миграция со старых сырых прокси'));
  });

  it('formats countries, expiries, bytes, and ShardX types per locale', () => {
    const trEn = createTranslator('en');
    const trRu = createTranslator('ru');

    assert.equal(formatCountryName('DE', 'Germany', 'en'), 'Germany');
    assert.equal(formatCountryName('DE', 'Germany', 'ru'), 'Германия');

    const now = Date.parse('2026-06-01T12:00:00Z');
    assert.equal(formatExpiry('2026-06-01T10:00:00Z', trEn.t, now), 'expired');
    assert.equal(formatExpiry('2026-06-01T10:00:00Z', trRu.t, now), 'истёк');
    assert.equal(formatExpiry('2026-06-01T22:00:00Z', trEn.t, now), '10h');
    assert.equal(formatExpiry('2026-06-01T22:00:00Z', trRu.t, now), '10ч');
    assert.equal(formatExpiry('2026-06-06T12:00:00Z', trEn.t, now), '5d');
    assert.equal(formatExpiry('2026-06-06T12:00:00Z', trRu.t, now), '5д');

    assert.equal(formatBytes(2048, trEn.t), '2K');
    assert.equal(formatBytes(2048, trRu.t), '2КБ');
    assert.equal(formatGb(2_147_483_648, trEn.t), '2.00 GB');
    assert.equal(formatGb(2_147_483_648, trRu.t), '2.00 ГБ');

    assert.equal(formatShardXResType('standart', trEn.t), 'Standard');
    assert.equal(formatShardXResType('standart', trRu.t), 'Стандарт');
    assert.equal(formatShardXCycle('monthly', trEn.t), 'Monthly');
    assert.equal(formatShardXCycle('monthly', trRu.t), 'Ежемесячно');
  });
});

describe('Compile-time ValidateLocale negative proof', () => {
  it('fails tsc when a key is missing, extra, or has mismatched placeholders', () => {
    const uiDir = path.join(REPO_ROOT, 'ui');
    const probeFile = path.join(uiDir, '.tmp-i18n-negative-check.ts');
    const tscBin = path.join(
      uiDir,
      'node_modules',
      '.bin',
      process.platform === 'win32' ? 'tsc.cmd' : 'tsc'
    );
    const badSource = `
      import type { ValidateLocale } from './src/i18n/types.ts';
      const base = {
        a: 'Hello {name}',
        b: 'Count {n}',
        p: { one: '{count} item', few: '{count} items', many: '{count} items' },
      } as const;
      const missingKey = {
        a: 'Привет {name}',
        p: { one: '{count} шт', few: '{count} шт', many: '{count} шт' },
      } as const;
      const extraKey = {
        a: 'Привет {name}',
        b: 'Число {n}',
        p: { one: '{count} шт', few: '{count} шт', many: '{count} шт' },
        c: 'Лишний',
      } as const;
      const badPlaceholder = {
        a: 'Привет {wrong}',
        b: 'Число {n}',
        p: { one: '{count} шт', few: '{wrong} шт', many: '{count} шт' },
      } as const;
      const wrongType = {
        a: 'Привет {name}',
        b: 'Число {n}',
        p: 'Not a plural object',
      } as const;
      const _1: ValidateLocale<typeof base, typeof missingKey> = missingKey;
      const _2: ValidateLocale<typeof base, typeof extraKey> = extraKey;
      const _3: ValidateLocale<typeof base, typeof badPlaceholder> = badPlaceholder;
      const _4: ValidateLocale<typeof base, typeof wrongType> = wrongType;
      void [_1, _2, _3, _4];
    `;

    fs.writeFileSync(probeFile, badSource, 'utf8');
    try {
      let failed = false;
      let stderrOut = '';
      try {
        execFileSync(
          process.platform === 'win32' ? 'cmd.exe' : tscBin,
          process.platform === 'win32'
            ? ['/c', tscBin, '--noEmit', '--strict', '--allowImportingTsExtensions', '--target', 'ES2022', '--module', 'ESNext', '--moduleResolution', 'bundler', probeFile]
            : ['--noEmit', '--strict', '--allowImportingTsExtensions', '--target', 'ES2022', '--module', 'ESNext', '--moduleResolution', 'bundler', probeFile],
          { cwd: uiDir, encoding: 'utf8', stdio: 'pipe' }
        );
      } catch (err: unknown) {
        failed = true;
        const e = err as { stdout?: string; stderr?: string };
        stderrOut = `${e.stdout ?? ''}\n${e.stderr ?? ''}`;
      }
      assert.ok(failed, 'tsc MUST reject broken locale parity');
      assert.ok(stderrOut.includes('Missing translation key'), 'Must catch missing key');
      assert.ok(stderrOut.includes('Extra translation key'), 'Must catch extra key');
      assert.ok(stderrOut.includes('Placeholder mismatch'), 'Must catch mismatched placeholder');
      assert.ok(stderrOut.includes('Expected plural entry'), 'Must catch string-vs-plural mismatch');
    } finally {
      if (fs.existsSync(probeFile)) fs.unlinkSync(probeFile);
    }
  });
});
