import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { api } from '../api';
import { createTranslator, type Locale, type TranslateFn, type TranslatePluralFn } from './index';

const STORAGE_KEY = 'pm_locale_v1';

function readStoredLocale(): Locale | null {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw === 'en' || raw === 'ru') return raw;
  } catch {
    // ignore storage access issues
  }
  return null;
}

export interface I18nContextValue {
  locale: Locale;
  setLocale: (next: Locale) => void;
  t: TranslateFn;
  tp: TranslatePluralFn;
}

const I18nContext = createContext<I18nContextValue | null>(null);

export function I18nProvider({ children }: { children: ReactNode }) {
  const [locale, setLocaleState] = useState<Locale>(() => readStoredLocale() ?? 'en');
  const userToggledRef = useRef(false);

  useEffect(() => {
    document.documentElement.lang = locale;
  }, [locale]);

  // Synchronize browser preference with backend SQLite + Windows system tray on startup.
  useEffect(() => {
    const stored = readStoredLocale();
    let cancelled = false;
    api
      .getLocale()
      .then((res) => {
        if (cancelled || userToggledRef.current) return;
        const serverLocale: Locale = res.locale === 'ru' ? 'ru' : 'en';
        if (stored === null) {
          if (serverLocale !== 'en') {
            setLocaleState(serverLocale);
            try {
              localStorage.setItem(STORAGE_KEY, serverLocale);
            } catch {
              // ignore
            }
          }
        } else if (stored !== serverLocale) {
          api.setLocale(stored).catch((err) => {
            console.warn('Failed to push stored locale to server:', err);
          });
        }
      })
      .catch((err) => {
        // Offline or server not yet reachable — keep local preference.
        console.warn('Failed to load locale from server:', err);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const setLocale = useCallback((next: Locale) => {
    userToggledRef.current = true;
    setLocaleState(next);
    document.documentElement.lang = next;
    try {
      localStorage.setItem(STORAGE_KEY, next);
    } catch {
      // ignore
    }
    api.setLocale(next).catch((err) => {
      console.warn('Failed to persist locale change to server:', err);
    });
  }, []);

  const value = useMemo<I18nContextValue>(() => {
    const tr = createTranslator(locale);
    return { locale, setLocale, t: tr.t, tp: tr.tp };
  }, [locale, setLocale]);

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nContextValue {
  const ctx = useContext(I18nContext);
  if (!ctx) {
    throw new Error('useI18n must be used within an I18nProvider');
  }
  return ctx;
}
