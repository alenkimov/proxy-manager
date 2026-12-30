import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { formatUtcToLocalInput, parseLocalInputToIso } from '../src/components/proxyViewModel.ts';

describe('proxyViewModel datetime-local conversion (BUG-05)', () => {
  it('round-trips UTC ISO timestamps through local datetime input without timezone drift', () => {
    const iso = '2026-12-30T15:30:00.000Z';
    const localInput = formatUtcToLocalInput(iso);
    const d = new Date(iso);
    const pad = (n: number) => String(n).padStart(2, '0');
    const expected = `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
    assert.equal(localInput, expected);
    assert.equal(parseLocalInputToIso(localInput), iso);
  });

  it('handles empty and invalid inputs cleanly', () => {
    assert.equal(formatUtcToLocalInput(null), '');
    assert.equal(formatUtcToLocalInput('not-a-date'), '');
    assert.equal(parseLocalInputToIso(''), null);
    assert.equal(parseLocalInputToIso('invalid'), null);
  });
});
