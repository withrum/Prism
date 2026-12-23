import type { WebRtcLeakResult } from "../types/prism";

const ICE_SERVERS: RTCIceServer[] = [
  { urls: "stun:stun.l.google.com:19302" },
  { urls: "stun:stun.cloudflare.com:3478" },
];

function isValidIpv4(ip: string): boolean {
  const parts = ip.split(".");
  if (parts.length !== 4) return false;
  return parts.every((p) => {
    if (!/^\d{1,3}$/.test(p)) return false;
    const n = Number(p);
    return n >= 0 && n <= 255;
  });
}

function expandIpv6(ip: string): number[] | null {
  let working = ip.toLowerCase();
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

function isValidIpv6(ip: string): boolean {
  return ip.includes(":") && expandIpv6(ip) !== null;
}

function normalizeIp(ip: string): string {
  const clean = ip.trim().toLowerCase().replace(/^\[|\]$/g, "");
  if (clean.includes(":")) {
    const groups = expandIpv6(clean);
    if (groups) {
      return groups.map((g) => g.toString(16).padStart(4, "0")).join(":");
    }
  }
  return clean;
}

function extractIpFromIceCandidate(cand: string): string | null {
  const trimmed = cand.trim();
  if (!trimmed) return null;
  const parts = trimmed.split(/\s+/);
  // RFC 8839: candidate:<foundation> <component> <transport> <priority> <connection-address> <port> typ <type> ...
  if (parts.length < 6) return null;
  if (!parts[0].startsWith("candidate:") && !parts[0].startsWith("a=candidate:")) {
    return null;
  }
  let addr = parts[4].trim();
  if (!addr || addr.toLowerCase().endsWith(".local")) return null;
  addr = addr.replace(/^\[|\]$/g, "");
  const zoneIdx = addr.indexOf("%");
  if (zoneIdx !== -1) addr = addr.slice(0, zoneIdx);
  if (isValidIpv4(addr) || isValidIpv6(addr)) {
    return addr;
  }
  return null;
}

function isPrivateIpv4Tuple(a: number, b: number): boolean {
  if (a === 10 || a === 127 || a === 0) return true;
  if (a === 169 && b === 254) return true;
  if (a === 172 && b >= 16 && b <= 31) return true;
  if (a === 192 && b === 168) return true;
  if (a === 100 && b >= 64 && b <= 127) return true;
  return false;
}

function isPrivateIp(ip: string): boolean {
  if (ip.includes(":")) {
    const groups = expandIpv6(ip);
    if (!groups) return false;
    const allZero = groups.every((g) => g === 0);
    const isLoopback = groups.slice(0, 7).every((g) => g === 0) && groups[7] === 1;
    if (allZero || isLoopback) return true;
    // IPv4-mapped ::ffff:a.b.c.d
    const isV4Mapped =
      groups.slice(0, 5).every((g) => g === 0) && groups[5] === 0xffff;
    if (isV4Mapped) {
      const a = (groups[6] >> 8) & 0xff;
      const b = groups[6] & 0xff;
      return isPrivateIpv4Tuple(a, b);
    }
    const g0 = groups[0];
    if ((g0 & 0xfe00) === 0xfc00) return true; // ULA fc00::/7
    if ((g0 & 0xffc0) === 0xfe80) return true; // Link-local fe80::/10
    if ((g0 & 0xff00) === 0xff00) return true; // Multicast ff00::/8
    return false;
  }
  const parts = ip.split(".").map((n) => Number(n));
  if (parts.length !== 4 || parts.some((n) => Number.isNaN(n) || n < 0 || n > 255)) {
    return false;
  }
  return isPrivateIpv4Tuple(parts[0], parts[1]);
}

export async function runWebRtcLeakCheck(
  vpnExitIps: string[],
  vpnConnected: boolean,
): Promise<WebRtcLeakResult> {
  if (typeof window === "undefined" || typeof RTCPeerConnection === "undefined") {
    return {
      status: "unavailable",
      publicIps: [],
      localIps: [],
      detail: "RTCPeerConnection unavailable",
    };
  }

  const publicSet = new Set<string>();
  const localSet = new Set<string>();
  let pc: RTCPeerConnection | null = null;

  try {
    pc = new RTCPeerConnection({ iceServers: ICE_SERVERS });
    pc.createDataChannel("prism-leak-check");

    await new Promise<void>((resolve) => {
      if (!pc) {
        resolve();
        return;
      }
      let done = false;
      const finish = () => {
        if (done) return;
        done = true;
        clearTimeout(timer);
        resolve();
      };

      const timer = setTimeout(finish, 2500);

      pc.onicecandidate = (evt) => {
        if (!evt.candidate) {
          finish();
          return;
        }
        const cand = evt.candidate.candidate || "";
        const ip = extractIpFromIceCandidate(cand);
        if (!ip || ip === "0.0.0.0" || ip === "::") return;
        if (isPrivateIp(ip)) localSet.add(ip);
        else publicSet.add(ip);
      };

      pc.onicegatheringstatechange = () => {
        if (pc?.iceGatheringState === "complete") finish();
      };

      pc.createOffer()
        .then((offer) => pc?.setLocalDescription(offer))
        .catch(() => finish());
    });
  } catch (e) {
    return {
      status: "unavailable",
      publicIps: [],
      localIps: [],
      detail: e instanceof Error ? e.message : String(e),
    };
  } finally {
    try {
      pc?.close();
    } catch {
      // ignore close errors
    }
  }

  const publicIps = Array.from(publicSet);
  const localIps = Array.from(localSet);
  const normalizedExit = new Set(
    vpnExitIps
      .map((ip) => ip.trim())
      .filter(Boolean)
      .map(normalizeIp),
  );

  if (publicIps.length === 0) {
    return {
      status: localIps.length > 0 ? "local_only" : "protected",
      publicIps,
      localIps,
    };
  }

  if (!vpnConnected) {
    return {
      status: "unavailable",
      publicIps,
      localIps,
      detail: "VPN disconnected — public candidates reflect direct network.",
    };
  }

  if (normalizedExit.size === 0) {
    return {
      status: "unavailable",
      publicIps,
      localIps,
      detail: "VPN exit IP unavailable — cannot verify WebRTC leak.",
    };
  }

  const mismatched = publicIps.filter((ip) => !normalizedExit.has(normalizeIp(ip)));
  if (mismatched.length > 0) {
    return { status: "leak", publicIps, localIps };
  }

  return {
    status: "protected",
    publicIps,
    localIps,
  };
}
