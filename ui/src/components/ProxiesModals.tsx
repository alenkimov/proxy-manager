import { Copy, ShieldAlert, Trash2 } from 'lucide-react';
import { localizeSwapError } from '../i18n/backend';
import { useI18n } from '../i18n/context';
import type {
  ProxyKind,
  ProxyProtocol,
  ProxyView,
  RevealedProxySecret,
  SwapPreviewItem,
} from '../types';
import type { parseBulkLinesLive } from '../utils/proxyParser';
import { ModalDialog } from './ModalDialog';
import { ProxyBulkEditor } from './ProxyBulkEditor';

type LiveBulkParseResult = ReturnType<typeof parseBulkLinesLive>;

interface ImportModalProps {
  open: boolean;
  busy: boolean;
  importRaw: string;
  setImportRaw: (v: string) => void;
  importProto: ProxyProtocol;
  setImportProto: (v: ProxyProtocol) => void;
  importKind: ProxyKind;
  setImportKind: (v: ProxyKind) => void;
  importTags: string;
  setImportTags: (v: string) => void;
  importMaxSlots: number;
  setImportMaxSlots: (v: number) => void;
  importAutoCheck: boolean;
  setImportAutoCheck: (v: boolean) => void;
  parsed: LiveBulkParseResult;
  onClose: () => void;
  onCommit: () => void;
}

export function ImportProxiesModal(props: ImportModalProps) {
  const { t } = useI18n();
  return (
    <ModalDialog
      open={props.open}
      title={t('proxies.importModalTitle')}
      onClose={props.onClose}
      footer={
        <>
          <button type="button" className="btn" onClick={props.onClose}>
            {t('common.cancel')}
          </button>
          <button
            type="button"
            className="btn btn-primary"
            onClick={props.onCommit}
            disabled={props.busy || props.parsed.validCount === 0}
          >
            {props.parsed.validCount > 0
              ? t('proxies.importSubmitCount', { count: props.parsed.validCount })
              : t('proxies.importSubmit')}
          </button>
        </>
      }
    >
      <ProxyBulkEditor
        value={props.importRaw}
        onChange={props.setImportRaw}
        defaultProtocol={props.importProto}
        parsed={props.parsed}
      />
      <div className="form-grid">
        <div className="field">
          <label>{t('proxies.defaultProtocol')}</label>
          <select
            className="select"
            value={props.importProto}
            onChange={(e) => props.setImportProto(e.target.value as ProxyProtocol)}
          >
            <option value="http">HTTP</option>
            <option value="socks5">SOCKS5</option>
            <option value="https">HTTPS</option>
          </select>
        </div>
        <div className="field">
          <label>{t('proxies.proxyType')}</label>
          <select
            className="select"
            value={props.importKind}
            onChange={(e) => props.setImportKind(e.target.value as ProxyKind)}
          >
            <option value="static_dc">{t('kind.static_dc')}</option>
            <option value="static_isp">{t('kind.static_isp')}</option>
            <option value="residential">{t('kind.residential')}</option>
            <option value="mobile">{t('kind.mobile')}</option>
          </select>
        </div>
        <div className="field">
          <label>{t('proxies.tagsField')}</label>
          <input
            className="input"
            placeholder="fast-eu, pool-a"
            value={props.importTags}
            onChange={(e) => props.setImportTags(e.target.value)}
          />
        </div>
        <div className="field">
          <label>{t('proxies.slotLimitField')}</label>
          <input
            className="input"
            type="number"
            min={1}
            max={100}
            value={props.importMaxSlots}
            onChange={(e) => props.setImportMaxSlots(Number(e.target.value) || 1)}
          />
        </div>
      </div>
      <label style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 12.5 }}>
        <input
          type="checkbox"
          checked={props.importAutoCheck}
          onChange={(e) => props.setImportAutoCheck(e.target.checked)}
        />
        {t('proxies.autoCheckAfterImport')}
      </label>
    </ModalDialog>
  );
}

export function BulkTagModal({
  open,
  count,
  value,
  setValue,
  onClose,
  onApply,
}: {
  open: boolean;
  count: number;
  value: string;
  setValue: (v: string) => void;
  onClose: () => void;
  onApply: () => void;
}) {
  const { t, tp } = useI18n();
  return (
    <ModalDialog
      open={open}
      title={tp('proxies.bulkTagTitle', count)}
      onClose={onClose}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose}>
            {t('common.cancel')}
          </button>
          <button type="button" className="btn btn-primary" onClick={onApply}>
            {t('common.apply')}
          </button>
        </>
      }
    >
      <div className="field">
        <label>{t('proxies.bulkTagLabel')}</label>
        <input
          className="input"
          autoFocus
          placeholder="fast-eu, pool-safe"
          value={value}
          onChange={(e) => setValue(e.target.value)}
        />
      </div>
    </ModalDialog>
  );
}

export function BulkMetaModal({
  open,
  count,
  slotsValue,
  setSlotsValue,
  onClose,
  onClearExpiry,
  onApply,
}: {
  open: boolean;
  count: number;
  slotsValue: string;
  setSlotsValue: (v: string) => void;
  onClose: () => void;
  onClearExpiry: () => void;
  onApply: () => void;
}) {
  const { t, tp } = useI18n();
  return (
    <ModalDialog
      open={open}
      title={tp('proxies.bulkMetaTitle', count)}
      onClose={onClose}
      footer={
        <>
          <button type="button" className="btn" onClick={onClearExpiry}>
            {t('proxies.clearExpiryBtn')}
          </button>
          <div style={{ flex: 1 }} />
          <button type="button" className="btn" onClick={onClose}>
            {t('common.cancel')}
          </button>
          <button
            type="button"
            className="btn btn-primary"
            disabled={!slotsValue.trim()}
            onClick={onApply}
          >
            {t('common.apply')}
          </button>
        </>
      }
    >
      <div className="field">
        <label>{t('proxies.bulkMetaLabel')}</label>
        <input
          className="input mono"
          type="number"
          min={1}
          max={100}
          autoFocus
          placeholder={t('proxies.bulkMetaPlaceholder')}
          value={slotsValue}
          onChange={(e) => setSlotsValue(e.target.value)}
        />
      </div>
    </ModalDialog>
  );
}

export function SwapAllModal({
  modal,
  onClose,
  onConfirm,
}: {
  modal: { proxy: ProxyView; plan: SwapPreviewItem[] } | null;
  onClose: () => void;
  onConfirm: () => void;
}) {
  const { t } = useI18n();
  return (
    <ModalDialog
      open={Boolean(modal)}
      title={t('proxies.swapAllTitle', { label: modal?.proxy.label ?? '' })}
      onClose={onClose}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose}>
            {t('common.cancel')}
          </button>
          <button
            type="button"
            className="btn btn-primary"
            disabled={!modal || modal.plan.length === 0}
            onClick={onConfirm}
          >
            {t('proxies.swapAllConfirm')}
          </button>
        </>
      }
    >
      {modal && modal.plan.length === 0 ? (
        <p className="sec" style={{ margin: 0 }}>
          {t('proxies.swapAllEmpty')}
        </p>
      ) : (
        <div className="surface-card">
          <table className="data-grid">
            <thead>
              <tr>
                <th>{t('proxies.swapColProject')}</th>
                <th>{t('proxies.swapColSlot')}</th>
                <th>{t('proxies.swapColTarget')}</th>
              </tr>
            </thead>
            <tbody>
              {modal?.plan.map((item) => (
                <tr key={item.slot_id}>
                  <td className="mono">{item.project_slug}</td>
                  <td>
                    <strong>{item.label}</strong>{' '}
                    <span className="muted mono">({item.external_identity_id})</span>
                  </td>
                  <td>
                    {item.new_proxy_id ? (
                      <span className="pill pill-green">
                        → {item.new_proxy_label ?? item.new_proxy_id}
                      </span>
                    ) : (
                      <span className="pill pill-red">{localizeSwapError(item.error, t)}</span>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </ModalDialog>
  );
}

export function RevealSecretModal({
  secret,
  onClose,
  onCopyUrl,
}: {
  secret: RevealedProxySecret | null;
  onClose: () => void;
  onCopyUrl: (url: string) => void;
}) {
  const { t } = useI18n();
  return (
    <ModalDialog
      open={Boolean(secret)}
      title={t('proxies.revealTitle')}
      onClose={onClose}
      footer={
        <button type="button" className="btn btn-primary" onClick={onClose}>
          {t('common.close')}
        </button>
      }
    >
      {secret && (
        <>
          <div className="pill pill-amber" style={{ alignSelf: 'flex-start' }}>
            <ShieldAlert size={12} /> {t('proxies.revealWarning')}
          </div>
          <pre className="code-block">{secret.formatted_url}</pre>
          {secret.rotation_url && (
            <div className="field">
              <label>{t('proxies.rotationUrlLabel')}</label>
              <pre className="code-block">{secret.rotation_url}</pre>
            </div>
          )}
          <button
            type="button"
            className="btn"
            style={{ alignSelf: 'flex-start' }}
            onClick={() => onCopyUrl(secret.formatted_url)}
          >
            <Copy size={13} /> {t('common.copyUrl')}
          </button>
        </>
      )}
    </ModalDialog>
  );
}

export function ConfirmDeleteModal({
  ids,
  onClose,
  onConfirm,
}: {
  ids: string[];
  onClose: () => void;
  onConfirm: (ids: string[]) => void;
}) {
  const { t, tp } = useI18n();
  return (
    <ModalDialog
      open={ids.length > 0}
      title={tp('proxies.deleteConfirmTitle', ids.length)}
      onClose={onClose}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose}>
            {t('common.cancel')}
          </button>
          <button type="button" className="btn btn-danger" onClick={() => onConfirm(ids)}>
            <Trash2 size={13} /> {t('proxies.deleteConfirmBtn', { count: ids.length })}
          </button>
        </>
      }
    >
      <p className="sec" style={{ margin: 0, fontSize: 12.5 }}>
        {t('proxies.deleteConfirmBody')}
      </p>
    </ModalDialog>
  );
}

type ShortcutLabelKey =
  | 'proxies.scSearch'
  | 'proxies.scSelectAll'
  | 'proxies.scDragSelect'
  | 'proxies.scCopy'
  | 'proxies.scNavigate'
  | 'proxies.scToggleRow'
  | 'proxies.scCheckSelected'
  | 'proxies.scAddTag'
  | 'proxies.scImport'
  | 'proxies.scDeleteSelected'
  | 'proxies.scSwitchTabs'
  | 'proxies.scDismiss';

const SHORTCUT_ROWS: ReadonlyArray<
  readonly [labelKey: ShortcutLabelKey, keys: ReadonlyArray<string>]
> = [
  ['proxies.scSearch', ['Ctrl', 'F', '@sep', '/']],
  ['proxies.scSelectAll', ['Ctrl', 'A']],
  ['proxies.scDragSelect', ['@hold', '@or', 'Shift']],
  ['proxies.scCopy', ['Ctrl', 'C']],
  ['proxies.scNavigate', ['↑', '↓', '@sep', 'J', 'K']],
  ['proxies.scToggleRow', ['Space']],
  ['proxies.scCheckSelected', ['R']],
  ['proxies.scAddTag', ['T']],
  ['proxies.scImport', ['I']],
  ['proxies.scDeleteSelected', ['Del']],
  ['proxies.scSwitchTabs', ['Alt', '1..6']],
  ['proxies.scDismiss', ['Esc']],
];

export function ShortcutsModal({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { t } = useI18n();
  return (
    <ModalDialog
      open={open}
      title={t('proxies.shortcutsModalTitle')}
      onClose={onClose}
      footer={
        <button type="button" className="btn btn-primary" onClick={onClose}>
          {t('common.gotIt')}
        </button>
      }
    >
      <div className="shortcut-list">
        {SHORTCUT_ROWS.map(([labelKey, keys]) => (
          <div key={labelKey} className="shortcut-row">
            <span className="sec">{t(labelKey)}</span>
            <span className="shortcut-keys">
              {keys.map((k, idx) =>
                k === '@sep' ? (
                  <span key={`${labelKey}-${idx}`} className="muted">
                    /
                  </span>
                ) : k === '@or' ? (
                  <span key={`${labelKey}-${idx}`} className="muted">
                    {t('proxies.scOr')}
                  </span>
                ) : (
                  <kbd key={`${labelKey}-${idx}`} className="kbd">
                    {k === '@hold' ? t('proxies.scDragHold') : k}
                  </kbd>
                )
              )}
            </span>
          </div>
        ))}
      </div>
    </ModalDialog>
  );
}
