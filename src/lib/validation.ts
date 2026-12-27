const BIDI_AND_CONTROL_SINGLE_LINE =
  /[\u202A-\u202E\u2066-\u2069\u200E\u200F\u061C\x00-\x08\x0B\x0C\x0E-\x1F\x7F]/g;
const NEWLINES_RE = /[\r\n]+/g;

/** Strip Unicode BiDi control/override/isolate characters and ASCII C0/DEL control chars. */
export function stripBidiAndControl(raw: string, allowNewlines = false): string {
  const cleaned = raw.replace(BIDI_AND_CONTROL_SINGLE_LINE, "");
  return allowNewlines ? cleaned : cleaned.replace(NEWLINES_RE, " ");
}

/** Sanitize single-line HTTP header values such as custom User-Agent. */
export function sanitizeSingleLineHeader(raw: string): string {
  return stripBidiAndControl(raw, false).trim();
}

export function isValidHttpUrl(raw: string, opts?: { httpsOnly?: boolean }): boolean {
  const s = raw.trim();
  if (!s) return false;
  try {
    const u = new URL(s);
    const schemeOk = opts?.httpsOnly
      ? u.protocol === "https:"
      : u.protocol === "https:" || u.protocol === "http:";
    return schemeOk && Boolean(u.hostname);
  } catch {
    return false;
  }
}

/** Strict IPv4 validation rejecting leading zeros (e.g. `010.0.0.1`). */
export function isValidIpv4(raw: string): boolean {
  const parts = raw.trim().split(".");
  if (parts.length !== 4) return false;
  return parts.every((p) => {
    if (!/^(0|[1-9]\d{0,2})$/.test(p)) return false;
    const n = Number(p);
    return n >= 0 && n <= 255;
  });
}

/** Expand an IPv6 literal (with optional `::` compression and IPv4-mapped tail) to 8 16-bit groups. */
export function expandIpv6(ip: string): number[] | null {
  let working = ip.trim().toLowerCase().replace(/^\[|\]$/g, "");
  if (!working.includes(":")) return null;
  if (working.includes(".")) {
    const lastColon = working.lastIndexOf(":");
    if (lastColon === -1) return null;
    const v4 = working.slice(lastColon + 1);
    if (!isValidIpv4(v4)) return null;
    const [a, b, c, d] = v4.split(".").map(Number);
    const hi = ((a << 8) | b).toString(16);
    const lo = ((c << 8) | d).toString(16);
    working = `${working.slice(0, lastColon + 1)}${hi}:${lo}`;
  }
  const halves = working.split("::");
  if (halves.length > 2) return null;
  const left = halves[0] ? halves[0].split(":") : [];
  const right = halves.length === 2 && halves[1] ? halves[1].split(":") : [];
  const isGroup = (g: string) => /^[0-9a-f]{1,4}$/.test(g);
  if (!left.every(isGroup) || !right.every(isGroup)) return null;

  let groups: string[];
  if (halves.length === 2) {
    const missing = 8 - (left.length + right.length);
    if (missing < 1) return null;
    groups = [...left, ...Array(missing).fill("0"), ...right];
  } else {
    if (left.length !== 8) return null;
    groups = left;
  }
  return groups.map((g) => parseInt(g, 16));
}

export function isValidIpv6(raw: string): boolean {
  return expandIpv6(raw) !== null;
}

export function isValidIp(raw: string): boolean {
  const s = raw.trim();
  if (!s) return false;
  return isValidIpv4(s) || isValidIpv6(s);
}

export function isValidCidr(raw: string): boolean {
  const s = raw.trim();
  const parts = s.split("/");
  if (parts.length !== 2) return false;
  const [addr, prefixRaw] = parts;
  if (!/^(0|[1-9]\d{0,2})$/.test(prefixRaw)) return false;
  const prefix = Number(prefixRaw);
  if (isValidIpv4(addr)) return prefix >= 0 && prefix <= 32;
  if (isValidIpv6(addr)) return prefix >= 0 && prefix <= 128;
  return false;
}

export function isValidIpOrCidrOrGeoip(raw: string): boolean {
  const s = raw.trim();
  if (!s) return false;
  if (/^geoip:[a-z0-9!_.-]+$/i.test(s)) return true;
  return isValidIp(s) || isValidCidr(s);
}

export function isValidDnsDomain(raw: string): boolean {
  const s = raw.trim();
  if (!s) return false;
  if (s.includes("://")) {
    try {
      const u = new URL(s);
      return ["https:", "tls:", "quic:", "h3:"].includes(u.protocol) && Boolean(u.hostname);
    } catch {
      return false;
    }
  }
  return !/[\s/]/.test(s) && s.includes(".") && !isValidIp(s);
}

const HOST_DOMAIN_RE =
  /^[a-zA-Z0-9]([a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?(\.[a-zA-Z0-9]([a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?)+$/;

export function isValidHostDomain(raw: string): boolean {
  const s = raw.trim();
  if (!s || s.includes("://") || /[\s/]/.test(s) || isValidIp(s)) return false;
  if (s.toLowerCase() === "localhost") return true;
  return HOST_DOMAIN_RE.test(s);
}

const MAX_U32 = 0xffffffff;

export function isValidRange(raw: string, allowZero: boolean): boolean {
  const s = raw.trim();
  if (!s) return false;
  const minAllowed = allowZero ? 0 : 1;
  const parts = s.split("-");
  if (parts.length === 1) {
    if (!/^\d+$/.test(parts[0])) return false;
    const v = Number(parts[0]);
    return Number.isInteger(v) && v >= minAllowed && v <= MAX_U32;
  }
  if (parts.length === 2) {
    const a = parts[0].trim();
    const b = parts[1].trim();
    if (!/^\d+$/.test(a) || !/^\d+$/.test(b)) return false;
    const lo = Number(a);
    const hi = Number(b);
    return (
      Number.isInteger(lo) &&
      Number.isInteger(hi) &&
      lo >= minAllowed &&
      lo <= hi &&
      hi <= MAX_U32
    );
  }
  return false;
}

export function isValidHex(raw: string): boolean {
  const s = raw.trim();
  return s.length > 0 && s.length % 2 === 0 && /^[0-9a-fA-F]+$/.test(s);
}

export function isValidBase64(raw: string): boolean {
  const s = raw.trim();
  if (!s || s.length % 4 !== 0 || !/^[A-Za-z0-9+/]+={0,2}$/.test(s)) return false;
  try {
    atob(s);
    return true;
  } catch {
    return false;
  }
}

export function isValidRegex(pattern: string): boolean {
  if (!pattern) return false;
  try {
    // eslint-disable-next-line no-new
    new RegExp(pattern);
    return true;
  } catch {
    return false;
  }
}
