import type { GeneratedConfigPreview, ServerNode } from "../types/prism";
import { stripBidiAndControl } from "./validation";

const TIME_FMT_RU = new Intl.DateTimeFormat("ru-RU", {
  hour12: false,
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
});

const TIME_FMT_DEFAULT = new Intl.DateTimeFormat(undefined, {
  hour12: false,
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
});

export function sanitizeDisplayText(text: string): string {
  return stripBidiAndControl(text, false);
}

export function formatConfigPreviewText(
  preview: GeneratedConfigPreview,
  pairedLabel: string,
): string {
  return preview.secondary_config
    ? `# ${preview.primary_name}\n${preview.primary_config}\n\n# ${pairedLabel} ${preview.secondary_name}\n${preview.secondary_config}`
    : preview.primary_config;
}

export function redactProxyUrlsAndSecrets(text: string, privacyMode: boolean): string {
  let out = text.replace(
    /([a-z][a-z0-9+.-]*:\/\/[^:\s/@]+:)([^@\s/]+)(@)/gi,
    "$1***$3",
  );
  if (privacyMode) {
    out = out.replace(
      /("obfs_password"\s*:\s*")([^"]+)(")/gi,
      "$1***$3",
    );
  }
  return out;
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let idx = 0;
  let val = bytes;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx += 1;
  }
  return val >= 100 || idx === 0 ? `${Math.round(val)} ${units[idx]}` : `${val.toFixed(1)} ${units[idx]}`;
}

export function formatSpeed(bps: number): string {
  return `${formatBytes(bps)}/s`;
}

export function formatRelativeTime(
  tsMs: number | null,
  neverLabel = "Never",
  lang: "en" | "ru" = "en",
): string {
  if (!tsMs) return neverLabel;
  const deltaSec = Math.max(0, Math.floor((Date.now() - tsMs) / 1000));
  if (lang === "ru") {
    if (deltaSec < 60) return `${deltaSec} с назад`;
    const min = Math.floor(deltaSec / 60);
    if (min < 60) return `${min} мин назад`;
    const hr = Math.floor(min / 60);
    if (hr < 24) return `${hr} ч назад`;
    const d = Math.floor(hr / 24);
    return `${d} дн назад`;
  }
  if (deltaSec < 60) return `${deltaSec}s ago`;
  const min = Math.floor(deltaSec / 60);
  if (min < 60) return `${min}m ago`;
  const hr = Math.floor(min / 60);
  if (hr < 24) return `${hr}h ago`;
  const d = Math.floor(hr / 24);
  return `${d}d ago`;
}

export function formatExpire(unixSec: number | null, lang: "en" | "ru" = "en"): string {
  if (!unixSec || unixSec <= 0) return "∞";
  const d = new Date(unixSec * 1000);
  if (Number.isNaN(d.getTime())) return lang === "ru" ? "Неизвестно" : "Unknown";
  return d.toLocaleDateString(lang === "ru" ? "ru-RU" : "en-US", {
    year: "numeric",
    month: "short",
    day: "numeric",
  });
}

export function formatInterval(
  minutes: number,
  offLabel = "Off",
  lang: "en" | "ru" = "en",
): string {
  if (minutes === 0) return offLabel;
  if (minutes < 60) return lang === "ru" ? `${minutes} мин` : `${minutes}m`;
  const hrs = minutes / 60;
  if (Number.isInteger(hrs)) return lang === "ru" ? `${hrs} ч` : `${hrs}h`;
  return lang === "ru" ? `${minutes} мин` : `${minutes}m`;
}

export function formatUptime(connectedAtMs: number | null, nowMs = Date.now()): string {
  if (!connectedAtMs) return "00:00:00";
  const totalSec = Math.max(0, Math.floor((nowMs - connectedAtMs) / 1000));
  const h = Math.floor(totalSec / 3600);
  const m = Math.floor((totalSec % 3600) / 60);
  const s = totalSec % 60;
  return [h, m, s].map((v) => String(v).padStart(2, "0")).join(":");
}

export function maskSensitive(text: string, privacyMode: boolean, placeholder = "••••••"): string {
  return privacyMode ? placeholder : sanitizeDisplayText(text);
}

/** Extract a leading regional indicator flag emoji if present in a server name. */
export function extractFlag(name: string): { flag: string | null; label: string } {
  const match = name.trim().match(/^(\p{Regional_Indicator}{2})\s*(.*)$/u);
  if (match) {
    return { flag: match[1], label: match[2] || name };
  }
  return { flag: null, label: name };
}

/** Convert a 2-letter regional indicator flag emoji (e.g. "🇫🇮") to ISO alpha-2 code ("FI"). */
export function flagToCountryCode(flag: string): string | null {
  const cps = Array.from(flag);
  if (cps.length !== 2) return null;
  const a = cps[0].codePointAt(0);
  const b = cps[1].codePointAt(0);
  if (
    a === undefined ||
    b === undefined ||
    a < 0x1f1e6 ||
    a > 0x1f1ff ||
    b < 0x1f1e6 ||
    b > 0x1f1ff
  ) {
    return null;
  }
  return String.fromCharCode(a - 0x1f1e6 + 65, b - 0x1f1e6 + 65);
}

export function protocolTag(node: ServerNode): string {
  const c = node.config;
  let base: string;
  if (c.kind === "vless") {
    const parts = ["VLESS"];
    if (c.transport.network && c.transport.network !== "tcp") {
      parts.push(c.transport.network.toUpperCase());
    }
    if (c.tls.security === "reality") parts.push("REALITY");
    else if (c.tls.security === "tls") parts.push("TLS");
    base = parts.join(" / ");
  } else if (c.kind === "trojan") {
    const parts = ["TROJAN"];
    if (c.transport.network && c.transport.network !== "tcp") {
      parts.push(c.transport.network.toUpperCase());
    }
    if (c.tls.security === "reality") parts.push("REALITY");
    else if (c.tls.security === "tls") parts.push("TLS");
    base = parts.join(" / ");
  } else if (c.kind === "hysteria2") {
    base = "HYSTERIA2 / TLS";
  } else if (c.kind === "wireguard") {
    base = node.protocol === "amneziawg" ? "AMNEZIAWG" : "WIREGUARD";
  } else {
    base = node.protocol.toUpperCase();
  }
  return node.raw_json ? `${base} / JSON` : base;
}

export function pingTone(pingMs: number | null, error: string | null): "green" | "orange" | "red" | "neutral" {
  if (pingMs !== null) {
    if (pingMs < 120) return "green";
    if (pingMs < 250) return "orange";
    return "red";
  }
  if (error) return "red";
  return "neutral";
}

export function formatTime(tsMs: number, lang: "en" | "ru" = "en"): string {
  const fmt = lang === "ru" ? TIME_FMT_RU : TIME_FMT_DEFAULT;
  return fmt.format(tsMs);
}
