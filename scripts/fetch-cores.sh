#!/usr/bin/env bash
set -euo pipefail

# Fetch latest official sing-box, xray, tun2proxy (and wintun.dll for Windows)
# into src-tauri/binaries/ using Tauri target-triple sidecar naming.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_DIR="$ROOT_DIR/src-tauri/binaries"
TARGET="linux"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --target)
      TARGET="${2:-linux}"
      shift 2
      ;;
    *)
      echo "Unknown flag: $1 (expected --target linux|windows|all)" >&2
      exit 1
      ;;
  esac
done

mkdir -p "$BIN_DIR"
TMP_DIR="$(mktemp -d -t prism-cores-XXXXXX)"
trap 'rm -rf "$TMP_DIR"' EXIT

pick_github_asset() {
  local repo="$1"
  local pattern="$2"
  local json=""

  # 1. Try gh CLI if available (uses authenticated/working endpoint when raw api.github.com stalls).
  if command -v gh >/dev/null 2>&1; then
    json="$(gh api "repos/${repo}/releases/latest" 2>/dev/null || true)"
  fi

  # 2. Try api.github.com over IPv4 with short connect timeout.
  if [[ -z "$json" ]]; then
    json="$(curl -4 -fsSL --connect-timeout 10 --max-time 30 \
      -H "User-Agent: Prism-Fetch-Cores/0.1" \
      -H "Accept: application/vnd.github+json" \
      "https://api.github.com/repos/${repo}/releases/latest" 2>/dev/null || true)"
  fi

  if [[ -n "$json" ]]; then
    printf '%s' "$json" | python3 -c '
import json, re, sys
pat = re.compile(sys.argv[1], re.IGNORECASE)
data = json.load(sys.stdin)
assets = data.get("assets", [])
picked = None
for asset in assets:
    name = asset.get("name", "")
    if pat.search(name):
        picked = asset
        break
if not picked:
    sys.exit("No asset matching " + pat.pattern + " in " + str(data.get("tag_name")))
name = picked["name"]
digest = picked.get("digest") or ""
sha = ""
m = re.match(r"^sha256:([0-9a-fA-F]{64})$", digest.strip())
if m:
    sha = m.group(1).lower()
cs_url = ""
target_low = name.lower()
for sfx in (".dgst", ".sha256", ".sha256sum"):
    for a in assets:
        if a.get("name", "").lower() == target_low + sfx:
            cs_url = a.get("browser_download_url", "")
            break
    if cs_url:
        break
if not cs_url:
    for a in assets:
        al = a.get("name", "").lower()
        if ("checksums" in al and al.endswith(".txt")) or "sha256sum" in al or al.endswith(".sha256"):
            cs_url = a.get("browser_download_url", "")
            break
print(data.get("tag_name", "unknown"))
print(name)
print(picked["browser_download_url"])
print(sha)
print(cs_url)
' "$pattern"
    return 0
  fi

  # 3. Fallback: resolve redirect tag from github.com and parse expanded_assets HTML.
  local loc tag html
  loc="$(curl -4 -fsSI --connect-timeout 10 --max-time 20 "https://github.com/${repo}/releases/latest" | tr -d '\r' | awk 'tolower($1)=="location:"{print $2}' | tail -n 1)"
  tag="${loc##*/}"
  if [[ -z "$tag" ]]; then
    echo "Failed to resolve latest release tag for $repo" >&2
    exit 1
  fi
  html="$(curl -4 -fsSL --connect-timeout 10 --max-time 30 "https://github.com/${repo}/releases/expanded_assets/${tag}")"
  printf '%s' "$html" | python3 -c '
import re, sys
repo, tag, pattern = sys.argv[1], sys.argv[2], sys.argv[3]
pat = re.compile(pattern, re.IGNORECASE)
html = sys.stdin.read()
entries = []
for m in re.finditer(r"href=\"(/[^\"]+/releases/download/[^\"]+)\"", html):
    href = m.group(1)
    entries.append((href.rsplit("/", 1)[-1], "https://github.com" + href))
picked = next(((n, u) for n, u in entries if pat.search(n)), None)
if not picked:
    sys.exit(f"No asset matching {pattern} in {repo}@{tag}")
name, url = picked
target_low = name.lower()
cs_url = ""
for sfx in (".dgst", ".sha256", ".sha256sum"):
    for n, u in entries:
        if n.lower() == target_low + sfx:
            cs_url = u
            break
    if cs_url:
        break
if not cs_url:
    for n, u in entries:
        nl = n.lower()
        if ("checksums" in nl and nl.endswith(".txt")) or "sha256sum" in nl or nl.endswith(".sha256"):
            cs_url = u
            break
print(tag)
print(name)
print(url)
print("")
print(cs_url)
' "$repo" "$tag" "$pattern"
}

verify_sha256() {
  local file="$1"
  local expected="$2"
  local label="$3"
  expected="$(printf '%s' "$expected" | tr '[:upper:]' '[:lower:]')"
  local actual=""
  if command -v sha256sum >/dev/null 2>&1; then
    actual="$(sha256sum "$file" | awk '{print tolower($1)}')"
  elif command -v shasum >/dev/null 2>&1; then
    actual="$(shasum -a 256 "$file" | awk '{print tolower($1)}')"
  else
    actual="$(python3 -c 'import hashlib,sys; print(hashlib.sha256(open(sys.argv[1],"rb").read()).hexdigest())' "$file")"
  fi
  if [[ "$actual" != "$expected" ]]; then
    echo "ERROR: SHA-256 mismatch for $label (expected $expected, got $actual)" >&2
    exit 1
  fi
  echo "    SHA-256 verified ($label)"
}

extract_sha256_from_file() {
  local cs_file="$1"
  local asset_name="$2"
  python3 -c '
import os, re, sys
cs_file, asset = sys.argv[1], os.path.basename(sys.argv[2]).lower()
text = open(cs_file, "r", encoding="utf-8", errors="ignore").read()
for line in text.splitlines():
    m = re.match(r"^\s*sha2?-?256\s*=\s*([0-9a-fA-F]{64})\s*$", line, re.IGNORECASE)
    if m:
        print(m.group(1).lower())
        sys.exit(0)
singles = []
for line in text.splitlines():
    s = line.strip()
    if not s or s.startswith("#"):
        continue
    parts = s.split()
    if re.fullmatch(r"[0-9a-fA-F]{64}", parts[0]):
        if len(parts) >= 2:
            fn = os.path.basename(parts[1].lstrip("*")).lower()
            if fn == asset:
                print(parts[0].lower())
                sys.exit(0)
        else:
            singles.append(parts[0].lower())
if len(singles) == 1:
    print(singles[0])
' "$cs_file" "$asset_name"
}

fetch_and_extract() {
  local label="$1"
  local repo="$2"
  local pattern="$3"
  local inner_names="$4"
  local out_path="$5"
  local is_linux="$6"

  echo "==> Fetching $label from $repo ..."
  local info
  info="$(pick_github_asset "$repo" "$pattern")"
  local tag asset_name url expected_sha cs_url
  tag="$(sed -n '1p' <<<"$info")"
  asset_name="$(sed -n '2p' <<<"$info")"
  url="$(sed -n '3p' <<<"$info")"
  expected_sha="$(sed -n '4p' <<<"$info")"
  cs_url="$(sed -n '5p' <<<"$info")"
  echo "    Release $tag -> $asset_name"

  local archive="$TMP_DIR/$asset_name"
  local work="$TMP_DIR/extract-$(basename "$out_path")"
  mkdir -p "$work"
  curl -4 -fL --connect-timeout 15 --retry 3 --progress-bar -o "$archive" "$url"

  if [[ -z "$expected_sha" && -n "$cs_url" ]]; then
    local cs_file="$TMP_DIR/checksum-$(basename "$out_path").txt"
    if curl -4 -fsSL --connect-timeout 10 --max-time 20 -o "$cs_file" "$cs_url"; then
      expected_sha="$(extract_sha256_from_file "$cs_file" "$asset_name")"
    fi
  fi
  if [[ -n "$expected_sha" ]]; then
    verify_sha256 "$archive" "$expected_sha" "$asset_name"
  else
    echo "    WARN: no SHA-256 digest or checksum file published for $asset_name" >&2
  fi

  case "$archive" in
    *.tar.gz|*.tgz)
      tar -xzf "$archive" -C "$work"
      ;;
    *.zip)
      unzip -qo "$archive" -d "$work"
      ;;
    *)
      echo "Unsupported archive format: $archive" >&2
      exit 1
      ;;
  esac

  local found=""
  IFS=',' read -ra names <<<"$inner_names"
  for candidate in "${names[@]}"; do
    found="$(find "$work" -type f -name "$candidate" | head -n 1 || true)"
    if [[ -n "$found" ]]; then
      break
    fi
  done

  if [[ -z "$found" ]]; then
    echo "Could not find any of [$inner_names] inside $asset_name" >&2
    find "$work" -maxdepth 3 >&2
    exit 1
  fi

  cp -f "$found" "$out_path"
  if [[ "$is_linux" == "1" ]]; then
    chmod +x "$out_path"
  fi
  echo "    Installed -> $out_path"

  # Copy Xray geo-assets alongside binaries when present in the archive.
  if [[ "$repo" == "XTLS/Xray-core" ]]; then
    for dat in geoip.dat geosite.dat; do
      local dat_found
      dat_found="$(find "$work" -type f -name "$dat" | head -n 1 || true)"
      if [[ -n "$dat_found" ]]; then
        cp -f "$dat_found" "$BIN_DIR/$dat"
        echo "    Installed -> $BIN_DIR/$dat"
      fi
    done
  fi
}

fetch_linux() {
  fetch_and_extract \
    "sing-box (linux-x64)" \
    "SagerNet/sing-box" \
    "linux-amd64\.tar\.gz$" \
    "sing-box" \
    "$BIN_DIR/sing-box-x86_64-unknown-linux-gnu" \
    "1"

  fetch_and_extract \
    "xray (linux-x64)" \
    "XTLS/Xray-core" \
    "^Xray-linux-64\.zip$" \
    "xray" \
    "$BIN_DIR/xray-x86_64-unknown-linux-gnu" \
    "1"

  fetch_and_extract \
    "tun2proxy (linux-x64)" \
    "tun2proxy/tun2proxy" \
    "x86_64-unknown-linux-gnu\.zip$" \
    "tun2proxy-bin,tun2proxy" \
    "$BIN_DIR/tun2proxy-x86_64-unknown-linux-gnu" \
    "1"

  echo "==> Verifying Linux binaries..."
  "$BIN_DIR/sing-box-x86_64-unknown-linux-gnu" version | head -n 2
  "$BIN_DIR/xray-x86_64-unknown-linux-gnu" version | head -n 2
  "$BIN_DIR/tun2proxy-x86_64-unknown-linux-gnu" --version | head -n 2
}

fetch_windows() {
  fetch_and_extract \
    "sing-box (windows-x64)" \
    "SagerNet/sing-box" \
    "windows-amd64\.zip$" \
    "sing-box.exe" \
    "$BIN_DIR/sing-box-x86_64-pc-windows-msvc.exe" \
    "0"

  fetch_and_extract \
    "xray (windows-x64)" \
    "XTLS/Xray-core" \
    "^Xray-windows-64\.zip$" \
    "xray.exe" \
    "$BIN_DIR/xray-x86_64-pc-windows-msvc.exe" \
    "0"

  fetch_and_extract \
    "tun2proxy (windows-x64)" \
    "tun2proxy/tun2proxy" \
    "x86_64-pc-windows-msvc\.zip$" \
    "tun2proxy-bin.exe,tun2proxy.exe" \
    "$BIN_DIR/tun2proxy-x86_64-pc-windows-msvc.exe" \
    "0"

  echo "==> Fetching wintun.dll (0.14.1, amd64)..."
  local wt_zip="$TMP_DIR/wintun.zip"
  local wt_dir="$TMP_DIR/wintun"
  local wt_sha256="07c256185d6ee3652e09fa55c0b673e2624b565e02c4b9091c79ca7d2f24ef51"
  curl -4 -fL --connect-timeout 15 --retry 3 --progress-bar -o "$wt_zip" "https://www.wintun.net/builds/wintun-0.14.1.zip"
  verify_sha256 "$wt_zip" "$wt_sha256" "wintun-0.14.1.zip"
  mkdir -p "$wt_dir"
  unzip -qo "$wt_zip" -d "$wt_dir"
  cp -f "$wt_dir/wintun/bin/amd64/wintun.dll" "$BIN_DIR/wintun.dll"
  echo "    Installed -> $BIN_DIR/wintun.dll"
}

case "$TARGET" in
  linux) fetch_linux ;;
  windows) fetch_windows ;;
  all) fetch_linux; fetch_windows ;;
  *)
    echo "Invalid --target '$TARGET' (expected linux|windows|all)" >&2
    exit 1
    ;;
esac

echo "==> Done. Binaries in $BIN_DIR:"
ls -lh "$BIN_DIR"
