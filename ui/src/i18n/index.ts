import { en } from './en.ts';
import { selectPluralCategory, type Locale, type PluralForms } from './plural.ts';
import { ru } from './ru.ts';
import type { PluralKeys, PluralParams, StringKeys, StringParams, ValidateLocale } from './types.ts';

// Compile-time parity check: missing keys, extra keys, or mismatched {placeholders} fail `tsc -b`.
type AssertRuParity = ValidateLocale<typeof en, typeof ru>;
const _assertRuParity: AssertRuParity = ru;
void _assertRuParity;

export type Dictionary = typeof en;
export type TranslationKey = StringKeys<Dictionary>;
export type PluralTranslationKey = PluralKeys<Dictionary>;

export type TranslateFn = <K extends TranslationKey>(
  key: K,
  ...args: StringParams<Dictionary[K]>
) => string;

export type TranslatePluralFn = <K extends PluralTranslationKey>(
  key: K,
  count: number,
  ...args: PluralParams<Dictionary[K]>
) => string;

export interface Translator {
  readonly locale: Locale;
  readonly t: TranslateFn;
  readonly tp: TranslatePluralFn;
}

const DICTS: Record<Locale, Record<string, string | PluralForms>> = { en, ru };

function interpolate(template: string, params?: Record<string, string | number>): string {
  if (!params) return template;
  return template.replace(/\{([a-zA-Z0-9_]+)\}/g, (match, name: string) =>
    Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : match
  );
}

export function createTranslator(locale: Locale): Translator {
  const dict = DICTS[locale];

  const t = (<K extends TranslationKey>(
    key: K,
    ...args: StringParams<Dictionary[K]>
  ): string => {
    const raw = dict[key];
    if (typeof raw !== 'string') return String(key);
    return interpolate(raw, args[0] as Record<string, string | number> | undefined);
  }) as TranslateFn;

  const tp = (<K extends PluralTranslationKey>(
    key: K,
    count: number,
    ...args: PluralParams<Dictionary[K]>
  ): string => {
    const raw = dict[key];
    if (!raw || typeof raw === 'string') return String(key);
    const cat = selectPluralCategory(locale, count);
    const template = raw[cat];
    const extra = args[0] as Record<string, string | number> | undefined;
    return interpolate(template, extra ? { ...extra, count } : { count });
  }) as TranslatePluralFn;

  return { locale, t, tp };
}

export { en } from './en.ts';
export { ru } from './ru.ts';
export type { Locale, PluralCategory, PluralForms } from './plural.ts';
export { selectPluralCategory } from './plural.ts';
