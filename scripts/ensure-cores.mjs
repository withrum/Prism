#!/usr/bin/env node
/**
 * Ensures pre-bundled VPN core binaries and Xray geo-assets exist in `src-tauri/binaries/`
 * before `tauri dev` or `tauri build`. Automatically invokes `fetch-cores.sh` (Linux) or
 * `fetch-cores.ps1` (Windows) when any required file is missing.
 */
import { spawnSync } from "node:child_process";
import { statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const rootDir = path.resolve(__dirname, "..");
const binDir = path.join(rootDir, "src-tauri", "binaries");

const force = process.argv.includes("--force");

if (process.env.PRISM_SKIP_CORE_FETCH === "1" && !force) {
  console.log("[ensure-cores] Skipped (PRISM_SKIP_CORE_FETCH=1).");
  process.exit(0);
}

const platform = process.platform;
const arch = process.arch;

let requiredFiles = null;

if (platform === "linux" && arch === "x64") {
  requiredFiles = [
    "sing-box-x86_64-unknown-linux-gnu",
    "xray-x86_64-unknown-linux-gnu",
    "tun2proxy-x86_64-unknown-linux-gnu",
    "geoip.dat",
    "geosite.dat",
  ];
} else if (platform === "win32" && arch === "x64") {
  requiredFiles = [
    "sing-box-x86_64-pc-windows-msvc.exe",
    "xray-x86_64-pc-windows-msvc.exe",
    "tun2proxy-x86_64-pc-windows-msvc.exe",
    "geoip.dat",
    "geosite.dat",
    "wintun.dll",
  ];
} else {
  console.warn(
    `[ensure-cores] Automatic core fetch currently targets linux/x64 and win32/x64 (detected ${platform}/${arch}).`,
  );
  console.warn(
    "[ensure-cores] Place sing-box, xray, tun2proxy (with Tauri target-triple suffix) and geoip.dat/geosite.dat in src-tauri/binaries/ manually.",
  );
  process.exit(0);
}

function findMissing(files) {
  return files.filter((file) => {
    try {
      const st = statSync(path.join(binDir, file));
      return !st.isFile() || st.size === 0;
    } catch {
      return true;
    }
  });
}

const missingBefore = findMissing(requiredFiles);

if (!force && missingBefore.length === 0) {
  console.log(`[ensure-cores] All ${requiredFiles.length} core assets present in src-tauri/binaries/.`);
  process.exit(0);
}

if (force) {
  console.log("[ensure-cores] --force specified; downloading latest core binaries...");
} else {
  console.log(`[ensure-cores] Missing core assets: ${missingBefore.join(", ")}`);
  console.log("[ensure-cores] Downloading official core binaries automatically...");
}

let result;
if (platform === "linux") {
  const scriptPath = path.join(rootDir, "scripts", "fetch-cores.sh");
  result = spawnSync("bash", [scriptPath, "--target", "linux"], {
    cwd: rootDir,
    stdio: "inherit",
  });
} else if (platform === "win32") {
  const scriptPath = path.join(rootDir, "scripts", "fetch-cores.ps1");
  const psArgs = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", scriptPath];
  result = spawnSync("powershell", psArgs, { cwd: rootDir, stdio: "inherit" });
  if (result.error && result.error.code === "ENOENT") {
    result = spawnSync("pwsh", psArgs, { cwd: rootDir, stdio: "inherit" });
  }
}

if (result?.error) {
  console.error(`[ensure-cores] Failed to launch fetch script: ${result.error.message}`);
  process.exit(1);
}

if (result?.status !== 0) {
  console.error(`[ensure-cores] Core download script exited with code ${result?.status ?? 1}.`);
  process.exit(result?.status ?? 1);
}

const missingAfter = findMissing(requiredFiles);
if (missingAfter.length > 0) {
  console.error(`[ensure-cores] Still missing after fetch: ${missingAfter.join(", ")}`);
  process.exit(1);
}

console.log("[ensure-cores] Core assets ready.");
