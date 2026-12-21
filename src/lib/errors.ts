import type { TranslationDict } from "../i18n/en";

function truncateDetail(s: string, maxLen = 140): string {
  const clean = s.replace(/\s+/g, " ").trim();
  if (clean.length <= maxLen) return clean;
  return `${clean.slice(0, maxLen).trimEnd()}…`;
}

/**
 * Translate structured Rust subscription error prefixes (`[sub:*]`) into localized EN/RU text
 * and compact legacy persisted error blobs so large JSON payloads never dump into toasts/banners.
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

  return truncateDetail(msg, 320);
}
