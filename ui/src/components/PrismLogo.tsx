export function PrismLogo({ size = 22 }: { size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 64 64"
      fill="none"
      aria-hidden="true"
      style={{ flexShrink: 0 }}
    >
      <rect
        x="2"
        y="2"
        width="60"
        height="60"
        rx="14"
        fill="#141418"
        stroke="rgba(255,255,255,0.14)"
        strokeWidth="2"
      />
      <path d="M9 36 L25.5 31" stroke="#F4F4F5" strokeWidth="3.4" strokeLinecap="round" />
      <path
        d="M25.5 31 L39.5 27.5"
        stroke="#60A5FA"
        strokeWidth="2.2"
        strokeLinecap="round"
        opacity="0.78"
      />
      <path
        d="M25.5 31 L42 35"
        stroke="#34D399"
        strokeWidth="2.2"
        strokeLinecap="round"
        opacity="0.78"
      />
      <path d="M39.5 27.5 L55 21" stroke="#60A5FA" strokeWidth="3.5" strokeLinecap="round" />
      <path d="M42 35 L55 41" stroke="#34D399" strokeWidth="3.5" strokeLinecap="round" />
      <path
        d="M32 14 L49 46 H15 Z"
        fill="rgba(255,255,255,0.04)"
        stroke="#F4F4F5"
        strokeWidth="3.1"
        strokeLinejoin="round"
      />
    </svg>
  );
}
