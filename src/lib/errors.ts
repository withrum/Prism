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
    case "Kill Switch disabled":
      return t.toasts.killSwitchDisabled;
  }

  if (msg.startsWith("[ks:no_nft]")) {
    return t.killSwitch.nftMissingWarning;
  }
  if (msg.startsWith("[ks:priv_linux]")) {
    return t.killSwitch.privLinuxHint;
  }
  if (msg.startsWith("[ks:priv_windows]")) {
    return t.killSwitch.privWindowsHint;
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

  // Server sync / import / core install & exit messages
  const syncedRoutingMatch = msg.match(/^Synced (\d+) server\(s\) \+ embedded routing profile$/);
  if (syncedRoutingMatch) {
    return t.toasts.syncedServersWithRouting.replace("{count}", syncedRoutingMatch[1]);
  }
  const syncedMatch = msg.match(/^Synced (\d+) server\(s\)$/);
  if (syncedMatch) {
    return t.toasts.syncedServers.replace("{count}", syncedMatch[1]);
  }
  const importedRoutingMatch = msg.match(/^Imported (\d+) server\(s\) \+ routing profile$/);
  if (importedRoutingMatch) {
    return t.toasts.importedServersWithRouting.replace("{count}", importedRoutingMatch[1]);
  }
  const importedMatch = msg.match(/^Imported (\d+) server\(s\)$/);
  if (importedMatch) {
    return t.toasts.importedServers.replace("{count}", importedMatch[1]);
  }
  const installedCoreMatch = msg.match(/^Installed ([^\s(]+) \(([^)]+)\)$/);
  if (installedCoreMatch) {
    return t.toasts.installedCore
      .replace("{core}", installedCoreMatch[1])
      .replace("{version}", installedCoreMatch[2]);
  }
  const coreExitedMatch = msg.match(/^Core `([^`]+)` exited unexpectedly \(([\s\S]+)\)$/);
  if (coreExitedMatch) {
    return t.toasts.coreExitedUnexpectedly
      .replace("{name}", coreExitedMatch[1])
      .replace("{status}", truncateDetail(coreExitedMatch[2], 120));
  }

  if (
    msg === "No servers imported yet. Add a subscription URL or import a server link first."
  ) {
    return t.errors.noServersImported;
  }
  if (
    msg === "Subscription URL must use http:// or https://" ||
    msg === "Subscription URL must be http(s)"
  ) {
    return t.errors.invalidSubUrl;
  }
  if (msg.startsWith("Invalid URL:")) {
    return t.errors.invalidUrlDetail.replace(
      "{detail}",
      truncateDetail(msg.slice("Invalid URL:".length), 140),
    );
  }
  if (msg.startsWith("Clipboard read failed:")) {
    return t.errors.clipboardReadFailed.replace(
      "{detail}",
      truncateDetail(msg.slice("Clipboard read failed:".length), 140),
    );
  }

  // Polkit & capability messages
  if (msg === "Removed Prism DNS & Kill Switch polkit rules.") {
    return t.toasts.polkitRulesRemoved;
  }
  if (msg === "DNS & Kill Switch polkit rules are not installed.") {
    return t.toasts.polkitRulesNotInstalled;
  }
  const capAlreadyMatch = msg.match(/^CAP_NET_ADMIN is already granted to (.+)$/);
  if (capAlreadyMatch) {
    return t.toasts.capAlreadyGranted.replace("{path}", capAlreadyMatch[1]);
  }
  const capGrantedMatch = msg.match(/^Granted CAP_NET_ADMIN to (.+)$/);
  if (capGrantedMatch) {
    return t.toasts.capGranted.replace("{path}", capGrantedMatch[1]);
  }

  // Auto-fallback reasons
  if (msg === "Auto-switched to xray to run native Xray JSON node configuration.") {
    return t.errors.autoFallbackRawJson;
  }
  if (msg.startsWith("Auto-switched to xray because sing-box does not support XHTTP")) {
    return t.errors.autoFallbackTransport;
  }

  // Core privilege_hint strings
  if (msg === "Running as root (TUN enabled).") return t.settings.cores.privRunningRoot;
  if (msg === "Install the core binary and grant CAP_NET_ADMIN for non-root TUN mode.") {
    return t.settings.cores.privInstallAndGrant;
  }
  if (msg === "CAP_NET_ADMIN granted — TUN ready without root.") {
    return t.settings.cores.privCapGranted;
  }
  const grantCmdMatch = msg.match(
    /^For TUN mode grant capability \(or click Grant TUN Access\): (sudo setcap .+)$/,
  );
  if (grantCmdMatch) {
    return t.settings.cores.privGrantCommand.replace("{cmd}", grantCmdMatch[1]);
  }
  if (msg === "Administrator + wintun.dll ready.") return t.settings.cores.privWinReady;
  if (msg === "Run Prism as Administrator for TUN modes.") return t.settings.cores.privWinNeedAdmin;
  if (msg === "Place wintun.dll beside the core executable for TUN modes.") {
    return t.settings.cores.privWinNeedWintun;
  }
  if (msg === "Place wintun.dll beside the core executable and run Prism as Administrator.") {
    return t.settings.cores.privWinNeedBoth;
  }

  // Linux privilege summary strings
  if (msg === "Running as root — TUN, DNS, and Kill Switch privileges are active.") {
    return t.settings.cores.linuxSummaryRoot;
  }
  if (
    msg ===
    "All bundled cores have CAP_NET_ADMIN; DNS polkit rule and Kill Switch helper are ready."
  ) {
    return t.settings.cores.linuxSummaryAllReady;
  }
  const setupNeededMatch = msg.match(
    /^One-time setup needed: (\d+) core\(s\) missing CAP_NET_ADMIN, DNS polkit rule and Kill Switch helper not installed\.$/,
  );
  if (setupNeededMatch) {
    return t.settings.cores.linuxSummarySetupNeeded.replace("{count}", setupNeededMatch[1]);
  }
  const missingCapsMatch = msg.match(/^(\d+) core\(s\) missing CAP_NET_ADMIN\.$/);
  if (missingCapsMatch) {
    return t.settings.cores.linuxSummaryMissingCaps.replace("{count}", missingCapsMatch[1]);
  }
  if (
    msg === "One-time setup update needed to install the passwordless Kill Switch helper (v3)."
  ) {
    return t.settings.cores.linuxSummaryNeedKsHelper;
  }
  if (
    msg ===
    "All cores have CAP_NET_ADMIN; install the one-time DNS polkit rule to silence Xray TUN prompts."
  ) {
    return t.settings.cores.linuxSummaryNeedDnsRule;
  }

  return truncateDetail(msg, 320);
}

export function formatCoreSource(src: string, t: TranslationDict): string {
  switch (src) {
    case "bundled":
      return t.settings.cores.sourceBundled;
    case "downloaded":
      return t.settings.cores.sourceDownloaded;
    case "custom":
      return t.settings.cores.sourceCustom;
    case "system":
      return t.settings.cores.sourceSystem;
    case "missing":
      return t.settings.cores.sourceMissing;
    default:
      return src;
  }
}

export function formatDnsSummary(summary: string, t: TranslationDict): string {
  const s = summary.trim();
  if (!s) return "";
  if (s === "DNS leak probe endpoint unreachable or timed out") {
    return t.stats.diagnostics.dnsSummaryUnreachable;
  }
  const directMatch = s.match(/^Direct mode: (\d+) resolver\(s\) detected$/);
  if (directMatch) {
    return t.stats.diagnostics.dnsSummaryDirect.replace("{count}", directMatch[1]);
  }
  if (s === "DNS resolver country differs from VPN exit") {
    return t.stats.diagnostics.dnsSummaryDiffCountry;
  }
  if (s === "No DNS leaks detected") {
    return t.stats.diagnostics.dnsSummarySafe;
  }
  if (s === "Could not fully verify resolver origin") {
    return t.stats.diagnostics.dnsSummaryUnverified;
  }
  return s;
}

export function formatServiceDetail(detail: string | null, t: TranslationDict): string {
  if (!detail) return "";
  const d = t.stats.diagnostics;
  switch (detail.trim()) {
    case "Region / IP restricted":
      return d.detailRestricted;
    case "Timeout":
      return d.detailTimeout;
    case "DNS error":
      return d.detailDnsError;
    case "Connection reset":
      return d.detailConnReset;
    case "Connection refused":
      return d.detailConnRefused;
    case "TLS error":
      return d.detailTlsError;
    case "Connect error":
      return d.detailConnectError;
    case "Unreachable":
      return d.detailUnreachable;
    default:
      return detail;
  }
}
