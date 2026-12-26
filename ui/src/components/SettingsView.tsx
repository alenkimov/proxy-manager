import { useEffect, useRef, useState } from 'react';
import { Check, Globe, RefreshCw, RotateCcw, SlidersHorizontal, Tag } from 'lucide-react';
import { createTranslator, type Locale } from '../i18n';
import { useI18n } from '../i18n/context';
import { formatDate } from '../i18n/format';
import type { VersionResponse } from '../types';

export type ManualUpdateCheckResult = 'up_to_date' | 'update_found' | 'offline';

interface Props {
  versionInfo: VersionResponse | null;
  onCheckUpdates: () => Promise<ManualUpdateCheckResult>;
  onToast: (msg: string) => void;
}

export function SettingsView({ versionInfo, onCheckUpdates, onToast }: Props) {
  const { locale, setLocale, t } = useI18n();
  const [checkState, setCheckState] = useState<'idle' | 'checking' | 'up_to_date'>('idle');
  const morphTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    return () => {
      if (morphTimerRef.current) clearTimeout(morphTimerRef.current);
    };
  }, []);

  const handleSelectLocale = (next: Locale) => {
    if (next === locale) return;
    setLocale(next);
    const nextTr = createTranslator(next);
    onToast(nextTr.t('settings.languageChangedToast'));
  };

  const handleResetTableLayout = () => {
    try {
      localStorage.removeItem('pm_sort_v1');
      localStorage.removeItem('pm_groupby_v1');
      localStorage.removeItem('pm_visible_cols_v2');
    } catch {
      // ignore
    }
    onToast(t('settings.resetTableToast'));
  };

  const handleManualUpdateCheck = async () => {
    if (checkState === 'checking') return;
    setCheckState('checking');
    const result = await onCheckUpdates();
    if (result === 'up_to_date') {
      setCheckState('up_to_date');
      if (morphTimerRef.current) clearTimeout(morphTimerRef.current);
      morphTimerRef.current = setTimeout(() => setCheckState('idle'), 1500);
    } else {
      setCheckState('idle');
      if (result === 'offline') {
        onToast(t('settings.updateCheckOfflineToast'));
      }
    }
  };

  const currentVersion = versionInfo?.version ?? __APP_VERSION__;
  const gitSha = versionInfo?.git_sha ?? 'local';
  const builtDate = versionInfo?.built_at ? formatDate(versionInfo.built_at, locale) : '—';

  return (
    <>
      <header className="command-bar">
        <div className="command-left">
          <span className="page-title">{t('settings.title')}</span>
          <span className="muted" style={{ fontSize: 12 }}>
            {t('settings.subtitle')}
          </span>
        </div>
      </header>

      <div className="scroll-pane">
        <section className="surface-card">
          <div className="surface-card-head">
            <div className="row-flex" style={{ gap: 8 }}>
              <Globe size={14} className="sec" />
              <strong style={{ fontSize: 12.5 }}>{t('settings.languageTitle')}</strong>
            </div>
            <span className="mono muted" style={{ fontSize: 11 }}>
              {locale.toUpperCase()}
            </span>
          </div>
          <div className="surface-card-body" style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
            <div
              className="row-flex"
              style={{ justifyContent: 'space-between', alignItems: 'center', gap: 16 }}
            >
              <div>
                <div style={{ fontWeight: 500, fontSize: 13 }}>{t('settings.languageLabel')}</div>
                <div className="muted" style={{ fontSize: 12, marginTop: 2 }}>
                  {t('settings.languageDesc')}
                </div>
              </div>
              <div className="segmented" role="radiogroup" aria-label={t('settings.languageLabel')}>
                <button
                  type="button"
                  role="radio"
                  aria-checked={locale === 'en'}
                  className={`seg-btn ${locale === 'en' ? 'active' : ''}`}
                  onClick={() => handleSelectLocale('en')}
                  data-testid="lang-en"
                >
                  {t('settings.langEn')}
                </button>
                <button
                  type="button"
                  role="radio"
                  aria-checked={locale === 'ru'}
                  className={`seg-btn ${locale === 'ru' ? 'active' : ''}`}
                  onClick={() => handleSelectLocale('ru')}
                  data-testid="lang-ru"
                >
                  {t('settings.langRu')}
                </button>
              </div>
            </div>

            <div
              className="muted"
              style={{
                fontSize: 12,
                padding: '9px 11px',
                borderRadius: 6,
                background: 'var(--bg-canvas)',
                border: '1px solid var(--border)',
              }}
            >
              {t('settings.traySyncNote')}
            </div>
          </div>
        </section>

        <section className="surface-card">
          <div className="surface-card-head">
            <div className="row-flex" style={{ gap: 8 }}>
              <SlidersHorizontal size={14} className="sec" />
              <strong style={{ fontSize: 12.5 }}>{t('settings.viewTitle')}</strong>
            </div>
          </div>
          <div className="surface-card-body" style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
            <div
              className="row-flex"
              style={{ justifyContent: 'space-between', alignItems: 'center', gap: 16 }}
            >
              <div>
                <div style={{ fontWeight: 500, fontSize: 13 }}>{t('settings.themeLabel')}</div>
                <div className="muted" style={{ fontSize: 12, marginTop: 2 }}>
                  {t('settings.themeDesc')}
                </div>
              </div>
              <span className="pill">{t('settings.themeSystemBadge')}</span>
            </div>

            <div style={{ height: 1, background: 'var(--border)' }} />

            <div
              className="row-flex"
              style={{ justifyContent: 'space-between', alignItems: 'center', gap: 16 }}
            >
              <div>
                <div style={{ fontWeight: 500, fontSize: 13 }}>{t('settings.resetTableLabel')}</div>
                <div className="muted" style={{ fontSize: 12, marginTop: 2 }}>
                  {t('settings.resetTableDesc')}
                </div>
              </div>
              <button type="button" className="btn btn-xs" onClick={handleResetTableLayout}>
                <RotateCcw size={11} /> {t('settings.resetTableBtn')}
              </button>
            </div>
          </div>
        </section>

        <section className="surface-card">
          <div className="surface-card-head">
            <div className="row-flex" style={{ gap: 8 }}>
              <Tag size={14} className="sec" />
              <strong style={{ fontSize: 12.5 }}>{t('settings.aboutTitle')}</strong>
            </div>
            <span className="mono muted" style={{ fontSize: 11 }}>
              v{currentVersion}
            </span>
          </div>
          <div className="surface-card-body">
            <div
              className="row-flex"
              style={{ justifyContent: 'space-between', alignItems: 'center', gap: 16 }}
            >
              <div>
                <div style={{ fontWeight: 500, fontSize: 13 }}>
                  {t('settings.aboutVersionLabel')}: <span className="mono">v{currentVersion}</span>
                </div>
                <div className="muted mono" style={{ fontSize: 12, marginTop: 2 }}>
                  {t('settings.aboutVersionMeta', { sha: gitSha, date: builtDate })}
                </div>
              </div>
              <button
                type="button"
                className="btn btn-xs"
                disabled={checkState === 'checking'}
                onClick={handleManualUpdateCheck}
                data-testid="check-updates-btn"
              >
                {checkState === 'up_to_date' ? (
                  <>
                    <Check size={12} style={{ color: 'var(--green)' }} /> {t('settings.upToDateBtn')}
                  </>
                ) : (
                  <>
                    <RefreshCw
                      size={11}
                      className={checkState === 'checking' ? 'pm-spin' : undefined}
                    />{' '}
                    {checkState === 'checking'
                      ? t('settings.checkingUpdatesBtn')
                      : t('settings.checkUpdatesBtn')}
                  </>
                )}
              </button>
            </div>
          </div>
        </section>
      </div>
    </>
  );
}
