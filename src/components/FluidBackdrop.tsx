//! Liquid Fluid ambient northern-lights aurora backdrop.
//! Built from GPU-composited multi-stop Gaussian CSS layers (`ellipse closest-side`)
//! plus a compact static cached SVG aurora veil (`viewBox="0 0 720 450"`, 5-sigma
//! `userSpaceOnUse` filter bounds so blur never clips, never exceeds WebKitGTK
//! filter surface limits, and never re-rasterizes per frame).
//! Zero WebGL — completely immune to WebKitGTK (Linux) DMA-BUF/viewport clipping bugs.

const PRIMARY_WAVE_D =
  "M -70 365 C 80 320, 195 192, 370 222 C 530 250, 615 165, 790 102";

const SECONDARY_WAVE_D =
  "M -70 158 C 105 218, 240 302, 415 250 C 555 208, 650 272, 790 322";

const CORE_FILAMENT_D =
  "M -50 348 C 95 305, 210 202, 375 228 C 532 251, 618 174, 770 118";

export function FluidBackdrop() {
  return (
    <div
      className="fluid-backdrop pointer-events-none absolute inset-0 overflow-hidden rounded-sheet"
      aria-hidden="true"
    >
      {/* Volumetric Gaussian ambient pools (ellipse closest-side -> alpha = 0 strictly inside bounds) */}
      <div className="fluid-blob fluid-blob-1" />
      <div className="fluid-blob fluid-blob-2" />
      <div className="fluid-blob fluid-blob-3" />

      {/* GPU-animated sweeping diagonal aurora silk light bands */}
      <div className="fluid-ribbon fluid-ribbon-1" />
      <div className="fluid-ribbon fluid-ribbon-2" />

      {/* Static velvety northern-lights silk ribbons (5-sigma userSpaceOnUse filter bounds -> zero clipping) */}
      <svg
        viewBox="0 0 720 450"
        preserveAspectRatio="xMidYMid slice"
        className="fluid-silk-svg pointer-events-none absolute inset-0 h-full w-full"
        aria-hidden="true"
      >
        <defs>
          <filter
            id="prism-fluid-veil-blur"
            filterUnits="userSpaceOnUse"
            x="-180"
            y="-150"
            width="1080"
            height="750"
          >
            <feGaussianBlur stdDeviation="22" />
          </filter>

          <filter
            id="prism-fluid-core-blur"
            filterUnits="userSpaceOnUse"
            x="-100"
            y="-100"
            width="920"
            height="650"
          >
            <feGaussianBlur stdDeviation="8" />
          </filter>

          <linearGradient id="prism-fluid-silk-1" x1="0%" y1="74%" x2="100%" y2="24%">
            <stop offset="0%" style={{ stopColor: "var(--fluid-wave-1)" }} stopOpacity="0" />
            <stop offset="18%" style={{ stopColor: "var(--fluid-wave-1)" }} stopOpacity="0.82" />
            <stop offset="56%" style={{ stopColor: "var(--fluid-wave-2)" }} stopOpacity="0.96" />
            <stop offset="86%" style={{ stopColor: "var(--fluid-wave-1)" }} stopOpacity="0.84" />
            <stop offset="100%" style={{ stopColor: "var(--fluid-wave-3)" }} stopOpacity="0" />
          </linearGradient>

          <linearGradient id="prism-fluid-silk-2" x1="0%" y1="30%" x2="100%" y2="70%">
            <stop offset="0%" style={{ stopColor: "var(--fluid-wave-3)" }} stopOpacity="0" />
            <stop offset="22%" style={{ stopColor: "var(--fluid-wave-2)" }} stopOpacity="0.72" />
            <stop offset="58%" style={{ stopColor: "var(--fluid-wave-3)" }} stopOpacity="0.8" />
            <stop offset="88%" style={{ stopColor: "var(--fluid-wave-1)" }} stopOpacity="0.6" />
            <stop offset="100%" style={{ stopColor: "var(--fluid-wave-2)" }} stopOpacity="0" />
          </linearGradient>

          <linearGradient id="prism-fluid-silk-core" x1="0%" y1="72%" x2="100%" y2="26%">
            <stop offset="0%" style={{ stopColor: "var(--fluid-wave-core)" }} stopOpacity="0" />
            <stop offset="24%" style={{ stopColor: "var(--fluid-wave-core)" }} stopOpacity="0.65" />
            <stop offset="58%" style={{ stopColor: "var(--fluid-wave-core)" }} stopOpacity="0.88" />
            <stop offset="86%" style={{ stopColor: "var(--fluid-wave-core)" }} stopOpacity="0.58" />
            <stop offset="100%" style={{ stopColor: "var(--fluid-wave-core)" }} stopOpacity="0" />
          </linearGradient>
        </defs>

        <g filter="url(#prism-fluid-veil-blur)">
          <path
            d={PRIMARY_WAVE_D}
            fill="none"
            stroke="url(#prism-fluid-silk-1)"
            strokeWidth="64"
            strokeOpacity="0.62"
            strokeLinecap="round"
          />
          <path
            d={SECONDARY_WAVE_D}
            fill="none"
            stroke="url(#prism-fluid-silk-2)"
            strokeWidth="56"
            strokeOpacity="0.5"
            strokeLinecap="round"
          />
        </g>

        <g filter="url(#prism-fluid-core-blur)">
          <path
            d={CORE_FILAMENT_D}
            fill="none"
            stroke="url(#prism-fluid-silk-core)"
            strokeWidth="10"
            strokeOpacity="0.54"
            strokeLinecap="round"
          />
        </g>
      </svg>
    </div>
  );
}
