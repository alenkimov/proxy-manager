import { Globe, RotateCcw, SlidersHorizontal } from 'lucide-react';
import { createTranslator, type Locale } from '../i18n';
import { useI18n } from '../i18n/context';

interface Props {
  onToast: (msg: string) => void;
}

export function SettingsView({ onToast }: Props) {
  const { locale, setLocale, t } = useI18n();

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
      </div>
    </>
  );
}
