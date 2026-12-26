import { useEffect, useId, useRef, useState } from 'react';
import { ChevronRight, Download, ShieldAlert, X } from 'lucide-react';
import { useI18n } from '../i18n/context';
import { formatBytes } from '../i18n/format';
import type { ReleaseManifest, ReleasePlatformAsset } from '../types';
import { PrismLogo } from './PrismLogo';

interface UpdateDialogProps {
  open: boolean;
  currentVersion: string;
  manifest: ReleaseManifest | null;
  critical: boolean;
  onUpdate: (asset: ReleasePlatformAsset | null) => void;
  onRemindLater: () => void;
  onSkipVersion: (version: string) => void;
}

function detectPlatformAsset(
  platforms?: Record<string, ReleasePlatformAsset>
): ReleasePlatformAsset | null {
  if (!platforms) return null;
  const ua = typeof navigator !== 'undefined' ? navigator.userAgent.toLowerCase() : '';
  if (ua.includes('win') && platforms.windows) return platforms.windows;
  if (ua.includes('mac') && platforms.macos) return platforms.macos;
  if (ua.includes('linux') && platforms.linux) return platforms.linux;
  return platforms.windows ?? platforms.linux ?? platforms.macos ?? null;
}

export function UpdateDialog({
  open,
  currentVersion,
  manifest,
  critical,
  onUpdate,
  onRemindLater,
  onSkipVersion,
}: UpdateDialogProps) {
  const { locale, t } = useI18n();
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const [applying, setApplying] = useState(false);

  useEffect(() => {
    const dialog = ref.current;
    if (!dialog) return;
    if (open && manifest && !dialog.open) {
      setApplying(false);
      dialog.showModal();
    } else if ((!open || !manifest) && dialog.open) {
      dialog.close();
    }
  }, [open, manifest]);

  if (!manifest) return null;

  const asset = detectPlatformAsset(manifest.platforms);
  const notes =
    locale === 'ru'
      ? (manifest.release_notes_ru?.length ? manifest.release_notes_ru : manifest.release_notes_en) ?? []
      : (manifest.release_notes_en?.length ? manifest.release_notes_en : manifest.release_notes_ru) ?? [];

  const subtitle = asset?.size_bytes
    ? t('update.subtitleWithSize', {
        current: currentVersion,
        size: formatBytes(asset.size_bytes, t),
      })
    : t('update.subtitle', { current: currentVersion });

  const handleApply = () => {
    setApplying(true);
    onUpdate(asset);
  };

  return (
    <dialog
      ref={ref}
      className="update-dialog"
      aria-labelledby={titleId}
      onCancel={(e) => {
        if (critical) {
          e.preventDefault();
        } else {
          onRemindLater();
        }
      }}
    >
      <div className="dialog-header">
        <div className="row-flex" style={{ gap: 10, flexWrap: 'nowrap' }}>
          <PrismLogo size={22} />
          <div style={{ minWidth: 0 }}>
            <h1 id={titleId}>{t('update.title', { version: manifest.version })}</h1>
            <div className="muted mono" style={{ fontSize: 11.5, marginTop: 1 }}>
              {subtitle}
            </div>
          </div>
        </div>
        {!critical && (
          <button
            type="button"
            className="btn-icon"
            aria-label={t('common.closeDialog')}
            onClick={onRemindLater}
          >
            <X size={16} />
          </button>
        )}
      </div>

      <div className="dialog-body">
        {critical && (
          <div className="update-critical-banner">
            <ShieldAlert size={15} />
            <span>{t('update.criticalNotice')}</span>
          </div>
        )}

        {notes.length > 0 && (
          <div className="update-notes-block">
            <div className="update-notes-title">{t('update.whatsNew')}</div>
            <ul className="update-notes-list">
              {notes.slice(0, 5).map((item, idx) => (
                <li key={idx}>{item}</li>
              ))}
            </ul>
          </div>
        )}

        {(manifest.technical_notes || asset?.sha256) && (
          <details className="update-tech-details">
            <summary>
              <ChevronRight size={13} className="update-tech-caret" />
              <span>{t('update.technicalDetails')}</span>
            </summary>
            <div className="update-tech-body mono">
              {manifest.technical_notes && <div>{manifest.technical_notes}</div>}
              {asset?.sha256 && (
                <div>
                  {t('update.shaLabel')}: {asset.sha256}
                </div>
              )}
            </div>
          </details>
        )}

        {applying && (
          <div className="thin-progress" role="progressbar" aria-label={t('update.btnDownloading')}>
            <div className="thin-progress-fill" style={{ width: '100%' }} />
          </div>
        )}
      </div>

      <div className="dialog-footer update-dialog-footer">
        {!critical && (
          <button
            type="button"
            className="btn btn-ghost"
            disabled={applying}
            onClick={() => onSkipVersion(manifest.version)}
          >
            {t('update.btnSkipVersion')}
          </button>
        )}
        <div className="row-flex" style={{ gap: 8, marginLeft: 'auto' }}>
          {!critical && (
            <button
              type="button"
              className="btn"
              disabled={applying}
              onClick={onRemindLater}
            >
              {t('update.btnRemindLater')}
            </button>
          )}
          <button
            type="button"
            className="btn btn-primary"
            disabled={applying}
            onClick={handleApply}
          >
            <Download size={13} />
            {applying
              ? t('update.btnDownloading')
              : critical
              ? t('update.btnUpdateNow')
              : t('update.btnUpdate')}
          </button>
        </div>
      </div>
    </dialog>
  );
}
