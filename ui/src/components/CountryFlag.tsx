import type { ReactNode } from 'react';

type StripeSpec = readonly [colors: readonly string[], weights?: readonly number[]];

const H_STRIPES: Record<string, StripeSpec> = {
  DE: [['#18181b', '#dc2626', '#facc15']],
  NL: [['#ae1c28', '#f8fafc', '#21468b']],
  PL: [['#f8fafc', '#dc143c']],
  ES: [['#aa151b', '#f1bf00', '#aa151b'], [1, 2, 1]],
  AT: [['#ed2939', '#f8fafc', '#ed2939']],
  RU: [['#f8fafc', '#0039a6', '#d52b1e']],
  UA: [['#0057b7', '#ffd700']],
  LT: [['#fdb913', '#006a44', '#c1272d']],
  LV: [['#9e3039', '#fff', '#9e3039'], [2, 1, 2]],
  EE: [['#0072ce', '#18181b', '#f8fafc']],
  BG: [['#f8fafc', '#00966e', '#d62612']],
  HU: [['#cd2a3e', '#f8fafc', '#436f4d']],
};

const V_STRIPES: Record<string, StripeSpec> = {
  FR: [['#0055a4', '#f8fafc', '#ef4135']],
  RO: [['#002b7f', '#fcd116', '#ce1126']],
  IT: [['#009246', '#f8fafc', '#ce2b37']],
  BE: [['#18181b', '#facc15', '#ef4444']],
  IE: [['#169b62', '#f8fafc', '#ff883e']],
  MD: [['#0046ae', '#ffd200', '#cc092f']],
  CA: [['#d80621', '#f8fafc', '#d80621'], [1, 2, 1]],
};

const NORDIC: Record<
  string,
  readonly [bg: string, cross: string, x: number, y: number, w: number, inner?: string]
> = {
  FI: ['#f8fafc', '#003580', 4.5, 4.5, 3],
  SE: ['#006aa7', '#fecc00', 4.5, 4.7, 2.6],
  NO: ['#ba0c2f', '#fff', 4.5, 4.4, 3.2, '#00205b'],
  DK: ['#c60c30', '#fff', 4.8, 4.9, 2.2],
};

const CUSTOM_FLAGS: Record<string, () => ReactNode> = {
  CZ: () => (
    <>
      <rect width="16" height="6" fill="#f8fafc" />
      <rect y="6" width="16" height="6" fill="#d7141a" />
      <polygon points="0,0 8,6 0,12" fill="#11457e" />
    </>
  ),
  CH: () => (
    <>
      <rect width="16" height="12" fill="#dc2626" />
      <rect x="6.5" y="2.5" width="3" height="7" fill="#fff" />
      <rect x="4.5" y="4.5" width="7" height="3" fill="#fff" />
    </>
  ),
  KZ: () => (
    <>
      <rect width="16" height="12" fill="#00afca" />
      <circle cx="8" cy="5.6" r="2.2" fill="#fec50c" />
    </>
  ),
  US: () => (
    <>
      <rect width="16" height="12" fill="#f8fafc" />
      {[0, 3.4, 6.8, 10.2].map((y, i) => (
        <rect key={y} y={y} width="16" height={i === 3 ? 1.8 : 1.7} fill="#b22234" />
      ))}
      <rect width="7.2" height="6.8" fill="#3c3b6e" />
    </>
  ),
  GB: () => (
    <>
      <rect width="16" height="12" fill="#012169" />
      <path d="M0,0 L16,12 M16,0 L0,12" stroke="#fff" strokeWidth="2.4" />
      <path d="M0,0 L16,12 M16,0 L0,12" stroke="#c8102e" strokeWidth="1.2" />
      <rect x="6.5" width="3" height="12" fill="#fff" />
      <rect y="4.5" width="16" height="3" fill="#fff" />
      <rect x="7.1" width="1.8" height="12" fill="#c8102e" />
      <rect y="5.1" width="16" height="1.8" fill="#c8102e" />
    </>
  ),
  TR: () => (
    <>
      <rect width="16" height="12" fill="#e30a17" />
      <circle cx="6.8" cy="6" r="2.8" fill="#fff" />
      <circle cx="7.6" cy="6" r="2.2" fill="#e30a17" />
      <circle cx="10.5" cy="6" r="0.9" fill="#fff" />
    </>
  ),
  JP: () => (
    <>
      <rect width="16" height="12" fill="#f8fafc" />
      <circle cx="8" cy="6" r="3.2" fill="#bc002d" />
    </>
  ),
  SG: () => (
    <>
      <rect width="16" height="6" fill="#ef3340" />
      <rect y="6" width="16" height="6" fill="#f8fafc" />
      <circle cx="4.5" cy="3" r="1.7" fill="#fff" />
      <circle cx="5.2" cy="3" r="1.4" fill="#ef3340" />
    </>
  ),
  BR: () => (
    <>
      <rect width="16" height="12" fill="#009c3b" />
      <polygon points="8,1.5 14.5,6 8,10.5 1.5,6" fill="#ffdf00" />
      <circle cx="8" cy="6" r="2.1" fill="#002776" />
    </>
  ),
};

function renderStripes([colors, weights]: StripeSpec, vertical: boolean): ReactNode {
  const total = weights ? weights.reduce((a, b) => a + b, 0) : colors.length;
  const extent = vertical ? 16 : 12;
  let offset = 0;
  return colors.map((fill, i) => {
    const size = (extent * (weights ? weights[i] : 1)) / total;
    const pos = offset;
    offset += size;
    return vertical ? (
      <rect key={i} x={pos} width={size + 0.05} height="12" fill={fill} />
    ) : (
      <rect key={i} y={pos} width="16" height={size + 0.05} fill={fill} />
    );
  });
}

function renderFlag(cc: string): ReactNode | null {
  const norm = cc === 'UK' ? 'GB' : cc;
  if (norm in H_STRIPES) return renderStripes(H_STRIPES[norm], false);
  if (norm in V_STRIPES) {
    const stripes = renderStripes(V_STRIPES[norm], true);
    if (norm === 'MD') {
      return (
        <>
          {stripes}
          <rect x="7.1" y="4.5" width="1.8" height="3" rx="0.5" fill="#7c4a1d" />
        </>
      );
    }
    if (norm === 'CA') {
      return (
        <>
          {stripes}
          <rect x="6.5" y="4" width="3" height="4" rx="0.5" fill="#d80621" />
        </>
      );
    }
    return stripes;
  }
  const nordic = NORDIC[norm];
  if (nordic) {
    const [bg, cross, x, y, w, inner] = nordic;
    return (
      <>
        <rect width="16" height="12" fill={bg} />
        <rect x={x} width={w} height="12" fill={cross} />
        <rect y={y} width="16" height={w} fill={cross} />
        {inner && (
          <>
            <rect x="5.3" width="1.6" height="12" fill={inner} />
            <rect y="5.2" width="16" height="1.6" fill={inner} />
          </>
        )}
      </>
    );
  }
  return CUSTOM_FLAGS[norm]?.() ?? null;
}

/**
 * Crisp 16x12 offline inline SVG flags so country codes look sharp on Windows
 * (where emoji flags render as two-letter text). Falls back to a clean ISO badge.
 */
export function CountryFlag({ code }: { code: string | null | undefined }) {
  if (!code) return null;
  const cc = code.trim().toUpperCase();
  const graphic = renderFlag(cc);
  if (!graphic) {
    return (
      <span className="flag-fallback mono" title={cc}>
        {cc}
      </span>
    );
  }
  return (
    <svg
      className="flag-svg"
      width="16"
      height="12"
      viewBox="0 0 16 12"
      aria-label={cc}
      role="img"
    >
      {graphic}
      <rect
        x="0.25"
        y="0.25"
        width="15.5"
        height="11.5"
        rx="1.8"
        fill="none"
        stroke="rgba(255,255,255,0.16)"
        strokeWidth="0.5"
      />
    </svg>
  );
}
