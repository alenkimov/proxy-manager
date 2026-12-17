import type { ReactNode } from 'react';

/**
 * Crisp 16x12 offline inline SVG flags so country codes look sharp on Windows
 * (where emoji flags render as ugly two-letter text). Falls back to a clean ISO badge.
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
      <clipPath id={`fl-${cc}`}>
        <rect width="16" height="12" rx="2" />
      </clipPath>
      <g clipPath={`url(#fl-${cc})`}>{graphic}</g>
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

function renderFlag(cc: string): ReactNode | null {
  switch (cc) {
    case 'DE':
      return (
        <>
          <rect width="16" height="4" fill="#18181b" />
          <rect y="4" width="16" height="4" fill="#dc2626" />
          <rect y="8" width="16" height="4" fill="#facc15" />
        </>
      );
    case 'NL':
      return (
        <>
          <rect width="16" height="4" fill="#ae1c28" />
          <rect y="4" width="16" height="4" fill="#f8fafc" />
          <rect y="8" width="16" height="4" fill="#21468b" />
        </>
      );
    case 'PL':
      return (
        <>
          <rect width="16" height="6" fill="#f8fafc" />
          <rect y="6" width="16" height="6" fill="#dc143c" />
        </>
      );
    case 'CZ':
      return (
        <>
          <rect width="16" height="6" fill="#f8fafc" />
          <rect y="6" width="16" height="6" fill="#d7141a" />
          <polygon points="0,0 8,6 0,12" fill="#11457e" />
        </>
      );
    case 'FR':
      return (
        <>
          <rect width="5.34" height="12" fill="#0055a4" />
          <rect x="5.34" width="5.33" height="12" fill="#f8fafc" />
          <rect x="10.67" width="5.33" height="12" fill="#ef4135" />
        </>
      );
    case 'ES':
      return (
        <>
          <rect width="16" height="3" fill="#aa151b" />
          <rect y="3" width="16" height="6" fill="#f1bf00" />
          <rect y="9" width="16" height="3" fill="#aa151b" />
        </>
      );
    case 'MD':
      return (
        <>
          <rect width="5.34" height="12" fill="#0046ae" />
          <rect x="5.34" width="5.33" height="12" fill="#ffd200" />
          <rect x="10.67" width="5.33" height="12" fill="#cc092f" />
          <rect x="7.1" y="4.5" width="1.8" height="3" rx="0.5" fill="#7c4a1d" />
        </>
      );
    case 'RO':
      return (
        <>
          <rect width="5.34" height="12" fill="#002b7f" />
          <rect x="5.34" width="5.33" height="12" fill="#fcd116" />
          <rect x="10.67" width="5.33" height="12" fill="#ce1126" />
        </>
      );
    case 'IT':
      return (
        <>
          <rect width="5.34" height="12" fill="#009246" />
          <rect x="5.34" width="5.33" height="12" fill="#f8fafc" />
          <rect x="10.67" width="5.33" height="12" fill="#ce2b37" />
        </>
      );
    case 'BE':
      return (
        <>
          <rect width="5.34" height="12" fill="#18181b" />
          <rect x="5.34" width="5.33" height="12" fill="#facc15" />
          <rect x="10.67" width="5.33" height="12" fill="#ef4444" />
        </>
      );
    case 'IE':
      return (
        <>
          <rect width="5.34" height="12" fill="#169b62" />
          <rect x="5.34" width="5.33" height="12" fill="#f8fafc" />
          <rect x="10.67" width="5.33" height="12" fill="#ff883e" />
        </>
      );
    case 'AT':
      return (
        <>
          <rect width="16" height="4" fill="#ed2939" />
          <rect y="4" width="16" height="4" fill="#f8fafc" />
          <rect y="8" width="16" height="4" fill="#ed2939" />
        </>
      );
    case 'CH':
      return (
        <>
          <rect width="16" height="12" fill="#dc2626" />
          <rect x="6.5" y="2.5" width="3" height="7" fill="#fff" />
          <rect x="4.5" y="4.5" width="7" height="3" fill="#fff" />
        </>
      );
    case 'FI':
      return (
        <>
          <rect width="16" height="12" fill="#f8fafc" />
          <rect x="4.5" width="3" height="12" fill="#003580" />
          <rect y="4.5" width="16" height="3" fill="#003580" />
        </>
      );
    case 'SE':
      return (
        <>
          <rect width="16" height="12" fill="#006aa7" />
          <rect x="4.5" width="2.6" height="12" fill="#fecc00" />
          <rect y="4.7" width="16" height="2.6" fill="#fecc00" />
        </>
      );
    case 'NO':
      return (
        <>
          <rect width="16" height="12" fill="#ba0c2f" />
          <rect x="4.5" width="3.2" height="12" fill="#fff" />
          <rect y="4.4" width="16" height="3.2" fill="#fff" />
          <rect x="5.3" width="1.6" height="12" fill="#00205b" />
          <rect y="5.2" width="16" height="1.6" fill="#00205b" />
        </>
      );
    case 'DK':
      return (
        <>
          <rect width="16" height="12" fill="#c60c30" />
          <rect x="4.8" width="2.2" height="12" fill="#fff" />
          <rect y="4.9" width="16" height="2.2" fill="#fff" />
        </>
      );
    case 'RU':
      return (
        <>
          <rect width="16" height="4" fill="#f8fafc" />
          <rect y="4" width="16" height="4" fill="#0039a6" />
          <rect y="8" width="16" height="4" fill="#d52b1e" />
        </>
      );
    case 'UA':
      return (
        <>
          <rect width="16" height="6" fill="#0057b7" />
          <rect y="6" width="16" height="6" fill="#ffd700" />
        </>
      );
    case 'KZ':
      return (
        <>
          <rect width="16" height="12" fill="#00afca" />
          <circle cx="8" cy="5.6" r="2.2" fill="#fec50c" />
        </>
      );
    case 'LT':
      return (
        <>
          <rect width="16" height="4" fill="#fdb913" />
          <rect y="4" width="16" height="4" fill="#006a44" />
          <rect y="8" width="16" height="4" fill="#c1272d" />
        </>
      );
    case 'LV':
      return (
        <>
          <rect width="16" height="12" fill="#9e3039" />
          <rect y="4.8" width="16" height="2.4" fill="#fff" />
        </>
      );
    case 'EE':
      return (
        <>
          <rect width="16" height="4" fill="#0072ce" />
          <rect y="4" width="16" height="4" fill="#18181b" />
          <rect y="8" width="16" height="4" fill="#f8fafc" />
        </>
      );
    case 'BG':
      return (
        <>
          <rect width="16" height="4" fill="#f8fafc" />
          <rect y="4" width="16" height="4" fill="#00966e" />
          <rect y="8" width="16" height="4" fill="#d62612" />
        </>
      );
    case 'HU':
      return (
        <>
          <rect width="16" height="4" fill="#cd2a3e" />
          <rect y="4" width="16" height="4" fill="#f8fafc" />
          <rect y="8" width="16" height="4" fill="#436f4d" />
        </>
      );
    case 'US':
      return (
        <>
          <rect width="16" height="12" fill="#f8fafc" />
          <rect y="0" width="16" height="1.7" fill="#b22234" />
          <rect y="3.4" width="16" height="1.7" fill="#b22234" />
          <rect y="6.8" width="16" height="1.7" fill="#b22234" />
          <rect y="10.2" width="16" height="1.8" fill="#b22234" />
          <rect width="7.2" height="6.8" fill="#3c3b6e" />
        </>
      );
    case 'GB':
    case 'UK':
      return (
        <>
          <rect width="16" height="12" fill="#012169" />
          <path d="M0,0 L16,12 M16,0 L0,12" stroke="#fff" strokeWidth="2.4" />
          <path d="M0,0 L16,12 M16,0 L0,12" stroke="#c8102e" strokeWidth="1.2" />
          <rect x="6.5" width="3" height="12" fill="#fff" />
          <rect y="4.5" width="16" height="3" fill="#fff" />
          <rect x="7.1" width="1.8" height="12" fill="#c8102e" />
          <rect y="5.1" width="16" height="1.8" fill="#c8102e" />
        </>
      );
    case 'CA':
      return (
        <>
          <rect width="4" height="12" fill="#d80621" />
          <rect x="4" width="8" height="12" fill="#f8fafc" />
          <rect x="12" width="4" height="12" fill="#d80621" />
          <rect x="6.5" y="4" width="3" height="4" rx="0.5" fill="#d80621" />
        </>
      );
    case 'TR':
      return (
        <>
          <rect width="16" height="12" fill="#e30a17" />
          <circle cx="6.8" cy="6" r="2.8" fill="#fff" />
          <circle cx="7.6" cy="6" r="2.2" fill="#e30a17" />
          <circle cx="10.5" cy="6" r="0.9" fill="#fff" />
        </>
      );
    case 'JP':
      return (
        <>
          <rect width="16" height="12" fill="#f8fafc" />
          <circle cx="8" cy="6" r="3.2" fill="#bc002d" />
        </>
      );
    case 'SG':
      return (
        <>
          <rect width="16" height="6" fill="#ef3340" />
          <rect y="6" width="16" height="6" fill="#f8fafc" />
          <circle cx="4.5" cy="3" r="1.7" fill="#fff" />
          <circle cx="5.2" cy="3" r="1.4" fill="#ef3340" />
        </>
      );
    case 'BR':
      return (
        <>
          <rect width="16" height="12" fill="#009c3b" />
          <polygon points="8,1.5 14.5,6 8,10.5 1.5,6" fill="#ffdf00" />
          <circle cx="8" cy="6" r="2.1" fill="#002776" />
        </>
      );
    default:
      return null;
  }
}
