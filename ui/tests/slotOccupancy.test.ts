import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import type { ProxyView, SlotView } from '../src/types.ts';
import {
  buildProxySlotMap,
  describeSlotBinding,
  formatProxySlotTooltip,
  formatSlotOccupancyLabel,
  getProxySlotOccupancy,
} from '../src/utils/slotOccupancy.ts';

function makeProxy(overrides: Partial<ProxyView>): ProxyView {
  return {
    id: 'p1',
    label: 'proxy-1',
    kind: 'static_dc',
    protocol: 'http',
    host: '10.0.0.1',
    port: 8080,
    has_auth: false,
    has_rotation_url: false,
    rotation_cooldown_sec: 0,
    last_rotated_at: null,
    max_slots: 5,
    active_slots_count: 8,
    account_slots_count: 4,
    aux_slots_count: 4,
    expires_at: null,
    provider_id: null,
    provider_meta: null,
    status: 'active',
    notes: '',
    bytes_in: 0,
    bytes_out: 0,
    tags: [],
    intel: null,
    domain_health: [],
    created_at: '2026-12-30T00:00:00Z',
    updated_at: '2026-12-30T00:00:00Z',
    ...overrides,
  };
}

function makeSlot(overrides: Partial<SlotView>): SlotView {
  return {
    id: 's1',
    project_id: 'prj1',
    project_slug: 'app',
    external_identity_id: 'u1',
    label: 'Worker 1',
    required_tags: [],
    target_domains: [],
    isolation_mode: 'shared_by_domain',
    failover_mode: 'per_domain',
    max_accounts_per_proxy_override: null,
    primary_proxy_id: 'p1',
    primary_proxy_label: 'proxy-1',
    pinned: false,
    http_proxy_url: 'http://s1:tok@127.0.0.1:8080',
    socks5_proxy_url: 'socks5://s1:tok@127.0.0.1:1080',
    domain_overrides: [],
    created_at: '2026-12-30T00:00:00Z',
    updated_at: '2026-12-30T00:00:00Z',
    ...overrides,
  };
}

describe('slotOccupancy', () => {
  it('measures max_slots limit against account slots rather than total including aux', () => {
    const proxy = makeProxy({
      max_slots: 5,
      active_slots_count: 8,
      account_slots_count: 4,
      aux_slots_count: 4,
    });
    const occ = getProxySlotOccupancy(proxy);
    assert.equal(occ.account, 4);
    assert.equal(occ.aux, 4);
    assert.equal(occ.isAtLimit, false);
    assert.equal(occ.ratio, 0.8);
    assert.equal(formatSlotOccupancyLabel(proxy), '4/5 +4');

    const full = makeProxy({
      max_slots: 5,
      active_slots_count: 6,
      account_slots_count: 5,
      aux_slots_count: 1,
    });
    assert.equal(getProxySlotOccupancy(full).isAtLimit, true);
    assert.equal(formatSlotOccupancyLabel(full), '5/5 +1');
  });

  it('maps both primary and override bindings and formats tooltips accurately', () => {
    const primaryAcct = makeSlot({ id: 's1', label: 'Acct 1', primary_proxy_id: 'p1' });
    const readonlySlot = makeSlot({
      id: 's2',
      label: 'Scanner',
      isolation_mode: 'shared_readonly',
      primary_proxy_id: 'p1',
    });
    const overrideSlot = makeSlot({
      id: 's3',
      label: 'Backup User',
      primary_proxy_id: 'p2',
      domain_overrides: [
        {
          domain_key: 'api.example.com',
          proxy_id: 'p1',
          reason: 'preflight_failover',
          created_at: '2026-12-30T00:00:00Z',
          expires_at: null,
        },
      ],
    });

    const map = buildProxySlotMap([primaryAcct, readonlySlot, overrideSlot]);
    const p1Slots = map.get('p1') ?? [];
    assert.equal(p1Slots.length, 3);
    assert.equal(describeSlotBinding('p1', primaryAcct), null);
    assert.equal(describeSlotBinding('p1', readonlySlot), 'readonly');
    assert.equal(describeSlotBinding('p1', overrideSlot), 'override: api.example.com');

    const tip = formatProxySlotTooltip('p1', p1Slots, 'Free');
    assert.equal(
      tip,
      [
        'app: Acct 1',
        'app: Scanner [readonly]',
        'app: Backup User [override: api.example.com]',
      ].join('\n')
    );
    assert.equal(formatProxySlotTooltip('p9', [], 'Free'), 'Free');
  });
});
