import type { TranslationDict } from "../i18n/en";

function truncateDetail(s: string, maxLen = 140): string {
  const clean = s.replace(/\s+/g, " ").trim();
  if (clean.length <= maxLen) return clean;
  return `${clean.slice(0, maxLen).trimEnd()}…`;
}

/**
 * Translate structured Rust subscription error prefixes (`[sub:*]`) and known backend toast
 * messages into localized EN/RU text, compacting large JSON payloads so they never flood the UI.
 */
export function formatBackendMessage(raw: string, t: TranslationDict): string {
  const msg = raw.trim();
  if (!msg) return msg;

  if (msg.startsWith("[sub:html]")) {
    return t.errors.subHtml;
  }
  if (msg.startsWith("[sub:http]")) {
    const detail = msg.slice("[sub:http]".length).trim();
    return detail ? `${t.errors.subHttp}: ${truncateDetail(detail, 200)}` : t.errors.subHttp;
  }
  if (msg.startsWith("[sub:empty]")) {
    return t.errors.subEmpty;
  }
  if (msg.startsWith("[sub:invalid_json]")) {
    const detail = msg.slice("[sub:invalid_json]".length).trim();
    return detail ? `${t.errors.subInvalidJson}: ${truncateDetail(detail, 100)}` : t.errors.subInvalidJson;
  }
  if (msg.startsWith("[sub:no_servers]")) {
    const detail = msg.slice("[sub:no_servers]".length).trim();
    return detail ? `${t.errors.subNoServers} (${truncateDetail(detail, 110)})` : t.errors.subNoServers;
  }

  // Handle legacy persisted English errors from older builds gracefully.
  if (msg.startsWith("No valid servers in subscription")) {
    const match = msg.match(/\(([\s\S]*)\)$/);
    const inner = match?.[1]?.trim();
    return inner ? `${t.errors.subNoServers} (${truncateDetail(inner, 100)})` : t.errors.subNoServers;
  }

  // Known backend toast messages
  switch (msg) {
    case "User data cleared":
      return t.toasts.userDataCleared;
    case "Settings reset to defaults":
      return t.toasts.settingsReset;
    case "TUN configuration reset":
      return t.toasts.tunReset;
    case "Background core service restarted":
      return t.toasts.serviceRestarted;
    case "Routing rules enabled":
      return t.toasts.routingEnabled;
    case "Routing rules bypassed":
      return t.toasts.routingBypassed;
    case "LAN proxy authentication enabled automatically":
      return t.toasts.lanAuthAutoEnabled;
  }

  const savedProfileMatch = msg.match(/^Saved routing profile `([\s\S]+)`$/);
  if (savedProfileMatch) {
    return t.toasts.savedRoutingProfile.replace("{name}", savedProfileMatch[1]);
  }
  const importedProfileMatch = msg.match(/^Imported routing profile `([\s\S]+)`$/);
  if (importedProfileMatch) {
    return t.toasts.importedRoutingProfile.replace("{name}", importedProfileMatch[1]);
  }
  const updatedGeoMatch = msg.match(/^Updated (geoip\.dat|geosite\.dat)$/);
  if (updatedGeoMatch) {
    return t.toasts.updatedGeoAsset.replace("{file}", updatedGeoMatch[1]);
  }
  const refreshedMatch = msg.match(/^Refreshed (\d+) subscription\(s\)$/);
  if (refreshedMatch) {
    return t.toasts.refreshedSubs.replace("{count}", refreshedMatch[1]);
  }
  const autoUpdatedMatch = msg.match(/^Auto-updated (\d+) subscription\(s\)$/);
  if (autoUpdatedMatch) {
    return t.toasts.autoUpdatedSubs.replace("{count}", autoUpdatedMatch[1]);
  }
  if (msg.startsWith("Autostart update failed:")) {
    return t.toasts.autostartFailed.replace(
      "{detail}",
      truncateDetail(msg.slice("Autostart update failed:".length), 140),
    );
  }
  if (msg.startsWith("Failed to save state:")) {
    return t.toasts.saveStateFailed.replace(
      "{detail}",
      truncateDetail(msg.slice("Failed to save state:".length), 140),
    );
  }

  return truncateDetail(msg, 320);
}
