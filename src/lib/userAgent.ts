import type { PrismSelectOption } from "../components/ui/PrismSelect";
import type { UserAgentPreset } from "../types/prism";

const VALID_USER_AGENT_PRESETS = new Set<string>(["default", "happ", "incy", "custom"]);

export function normalizeUserAgentPreset(preset: string | null | undefined): UserAgentPreset {
  const normalized = (preset ?? "").trim().toLowerCase();
  if (VALID_USER_AGENT_PRESETS.has(normalized)) {
    return normalized as UserAgentPreset;
  }
  return "default";
}

export function getUserAgentPresetOptions(
  labels: { uaDefault: string; uaCustom: string },
  appVersion?: string,
): PrismSelectOption<UserAgentPreset>[] {
  const defaultSuffix = appVersion ? `Prism/${appVersion}` : "Prism";
  return [
    { value: "default", label: `${labels.uaDefault} (${defaultSuffix})` },
    { value: "happ", label: "Happ" },
    { value: "incy", label: "INCY" },
    { value: "custom", label: labels.uaCustom },
  ];
}
