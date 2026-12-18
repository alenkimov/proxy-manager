export type Locale = 'en' | 'ru';

export type PluralCategory = 'one' | 'few' | 'many';

export interface PluralForms {
  readonly one: string;
  readonly few: string;
  readonly many: string;
}

export function selectPluralCategory(locale: Locale, count: number): PluralCategory {
  if (!Number.isFinite(count)) return 'many';
  const abs = Math.abs(count);
  if (!Number.isInteger(abs)) {
    return locale === 'ru' ? 'few' : 'many';
  }
  if (locale === 'en') {
    return abs === 1 ? 'one' : 'many';
  }
  const mod100 = abs % 100;
  const mod10 = abs % 10;
  if (mod10 === 1 && mod100 !== 11) return 'one';
  if (mod10 >= 2 && mod10 <= 4 && !(mod100 >= 12 && mod100 <= 14)) return 'few';
  return 'many';
}
