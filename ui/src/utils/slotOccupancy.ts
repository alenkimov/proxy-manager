import type { ProxyView, SlotView } from '../types';

export interface ProxySlotOccupancy {
  account: number;
  aux: number;
  total: number;
  ratio: number;
  isAtLimit: boolean;
}

export function buildProxySlotMap(slots: SlotView[]): Map<string, SlotView[]> {
  const map = new Map<string, SlotView[]>();
  const add = (proxyId: string, slot: SlotView) => {
    const arr = map.get(proxyId);
    if (!arr) {
      map.set(proxyId, [slot]);
    } else if (!arr.some((s) => s.id === slot.id)) {
      arr.push(slot);
    }
  };
  for (const s of slots) {
    if (s.primary_proxy_id) add(s.primary_proxy_id, s);
    for (const ov of s.domain_overrides) add(ov.proxy_id, s);
  }
  return map;
}

export function getProxySlotOccupancy(proxy: ProxyView): ProxySlotOccupancy {
  const account = proxy.account_slots_count ?? proxy.active_slots_count;
  const aux =
    proxy.aux_slots_count ?? Math.max(0, proxy.active_slots_count - account);
  const total = proxy.active_slots_count;
  const max = Math.max(1, proxy.max_slots);
  return {
    account,
    aux,
    total,
    ratio: Math.min(1, account / max),
    isAtLimit: account >= proxy.max_slots,
  };
}

export function describeSlotBinding(proxyId: string, slot: SlotView): string | null {
  if (slot.primary_proxy_id === proxyId) {
    return slot.isolation_mode === 'shared_readonly' ? 'readonly' : null;
  }
  const domains = slot.domain_overrides
    .filter((o) => o.proxy_id === proxyId)
    .map((o) => o.domain_key);
  return domains.length > 0 ? `override: ${domains.join(', ')}` : 'override';
}

export function formatSlotOccupancyLabel(proxy: ProxyView): string {
  const { account, aux } = getProxySlotOccupancy(proxy);
  return aux > 0 ? `${account}/${proxy.max_slots} +${aux}` : `${account}/${proxy.max_slots}`;
}

export function formatSlotCardSubtitle(proxyId: string, slot: SlotView): string {
  const tag = describeSlotBinding(proxyId, slot);
  const base = `${slot.project_slug} · ${slot.external_identity_id}`;
  return tag ? `${base} · ${tag}` : base;
}

export function formatProxySlotTooltip(
  proxyId: string,
  bound: SlotView[],
  freeLabel: string
): string {
  if (bound.length === 0) return freeLabel;
  return bound
    .map((s) => {
      const tag = describeSlotBinding(proxyId, s);
      return tag
        ? `${s.project_slug}: ${s.label} [${tag}]`
        : `${s.project_slug}: ${s.label}`;
    })
    .join('\n');
}
