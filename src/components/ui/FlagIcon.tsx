import type { HTMLAttributes, JSX, SVGAttributes } from "react";
import * as Flags from "country-flag-icons/react/1x1";
import { flagToCountryCode } from "../../lib/format";

type FlagComponent = (
  props: HTMLAttributes<HTMLElement & SVGElement> & SVGAttributes<HTMLElement & SVGElement>,
) => JSX.Element;

const FLAG_MAP = Flags as unknown as Record<string, FlagComponent | undefined>;

interface FlagIconProps {
  flag: string;
  className?: string;
}

/** Renders an inline SVG country flag for regional-indicator emojis (works on Windows 10/11 & Linux). */
export function FlagIcon({ flag, className = "h-5 w-5" }: FlagIconProps) {
  const code = flagToCountryCode(flag);
  const Component = code ? FLAG_MAP[code] : undefined;
  if (!Component) {
    return <span aria-hidden="true">{flag}</span>;
  }
  return (
    <span
      className={`inline-flex shrink-0 items-center justify-center overflow-hidden rounded-full ${className}`}
      aria-hidden="true"
    >
      <Component className="h-full w-full" />
    </span>
  );
}
