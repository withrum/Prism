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
for asset in data.get("assets", []):
    name = asset.get("name", "")
    if pat.search(name):
        print(data.get("tag_name", "unknown"))
        print(name)
        print(asset["browser_download_url"])
        sys.exit(0)
sys.exit("No asset matching " + pat.pattern + " in " + str(data.get("tag_name")))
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
for m in re.finditer(r"href=\"(/[^\"]+/releases/download/[^\"]+)\"", html):
    href = m.group(1)
    name = href.rsplit("/", 1)[-1]
    if pat.search(name):
        print(tag)
        print(name)
        print("https://github.com" + href)
        sys.exit(0)
sys.exit(f"No asset matching {pattern} in {repo}@{tag}")
' "$repo" "$tag" "$pattern"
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
  local tag asset_name url
  tag="$(sed -n '1p' <<<"$info")"
  asset_name="$(sed -n '2p' <<<"$info")"
  url="$(sed -n '3p' <<<"$info")"
  echo "    Release $tag -> $asset_name"

  local archive="$TMP_DIR/$asset_name"
  local work="$TMP_DIR/extract-$(basename "$out_path")"
  mkdir -p "$work"
  curl -4 -fL --connect-timeout 15 --retry 3 --progress-bar -o "$archive" "$url"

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
  curl -4 -fL --connect-timeout 15 --retry 3 --progress-bar -o "$wt_zip" "https://www.wintun.net/builds/wintun-0.14.1.zip"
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
