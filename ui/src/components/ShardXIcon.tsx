export const SHARDX_REF_URL = 'https://shardx.com?ref=3346';

interface Props {
  size?: number;
  className?: string;
}

/**
 * Official ShardX geometric mark (3 shards) extracted directly from shardx.com SVG logo.
 */
export function ShardXIcon({ size = 14, className }: Props) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 364 324"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      className={className}
      aria-hidden="true"
      style={{ flexShrink: 0, display: 'inline-block' }}
    >
      <path
        d="M129.918 22.3785C127.757 12.3868 113.992 11.0874 109.989 20.4972L0.899983 276.929C-3.57665 287.452 9.68159 296.495 17.8923 288.519L141.389 168.549C151.748 158.485 156.187 143.813 153.137 129.715L129.918 22.3785Z"
        fill="currentColor"
      />
      <path
        d="M202.867 153.958C188.351 149.544 177.352 137.662 174.096 122.88L149.847 12.7597C147.637 2.72529 159.73 -4.15073 167.264 2.85661L358.133 180.395C366.273 187.967 358.556 201.306 347.909 198.068L202.867 153.958Z"
        fill="currentColor"
      />
      <path
        d="M40.0848 322.367C29.5777 325.316 22.0942 312.303 29.9529 304.749L155.213 184.336C166.087 173.883 181.752 170.057 196.239 174.317L342.6 217.357C352.705 220.328 352.617 234.632 342.476 237.479L40.0848 322.367Z"
        fill="currentColor"
      />
    </svg>
  );
}
