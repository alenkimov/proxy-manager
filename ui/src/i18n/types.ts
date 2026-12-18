import type { PluralForms } from './plural.ts';

export type ExtractPlaceholders<S extends string> =
  S extends `${string}{${infer Param}}${infer Rest}`
    ? Param | ExtractPlaceholders<Rest>
    : never;

type ExactSamePlaceholders<A extends string, B extends string> =
  [ExtractPlaceholders<A>] extends [ExtractPlaceholders<B>]
    ? [ExtractPlaceholders<B>] extends [ExtractPlaceholders<A>]
      ? B
      : {
          readonly __error: 'Placeholder mismatch';
          readonly expected: ExtractPlaceholders<A>;
          readonly actual: ExtractPlaceholders<B>;
        }
    : {
        readonly __error: 'Placeholder mismatch';
        readonly expected: ExtractPlaceholders<A>;
        readonly actual: ExtractPlaceholders<B>;
      };

type ValidateEntry<Ref, Target> = Ref extends string
  ? Target extends string
    ? ExactSamePlaceholders<Ref, Target>
    : { readonly __error: 'Expected string entry' }
  : Ref extends PluralForms
    ? Target extends PluralForms
      ? {
          readonly one: ExactSamePlaceholders<Ref['one'], Target['one']>;
          readonly few: ExactSamePlaceholders<Ref['few'], Target['few']>;
          readonly many: ExactSamePlaceholders<Ref['many'], Target['many']>;
        }
      : { readonly __error: 'Expected plural entry' }
    : never;

export type ValidateLocale<
  Ref extends Record<string, string | PluralForms>,
  Target extends Record<string, string | PluralForms>,
> = {
  readonly [K in keyof Ref]: K extends keyof Target
    ? ValidateEntry<Ref[K], Target[K]>
    : { readonly __error: 'Missing translation key'; readonly key: K };
} & {
  readonly [K in Exclude<keyof Target, keyof Ref>]: {
    readonly __error: 'Extra translation key';
    readonly key: K;
  };
};

export type StringKeys<D extends Record<string, string | PluralForms>> = {
  [K in keyof D]: D[K] extends string ? K : never;
}[keyof D];

export type PluralKeys<D extends Record<string, string | PluralForms>> = {
  [K in keyof D]: D[K] extends PluralForms ? K : never;
}[keyof D];

export type StringParams<S extends string> = [ExtractPlaceholders<S>] extends [never]
  ? []
  : [params: Record<ExtractPlaceholders<S>, string | number>];

export type PluralExtraParams<P extends PluralForms> = Exclude<
  ExtractPlaceholders<P['one'] | P['few'] | P['many']>,
  'count'
>;

export type PluralParams<P extends PluralForms> = [PluralExtraParams<P>] extends [never]
  ? []
  : [params: Record<PluralExtraParams<P>, string | number>];
