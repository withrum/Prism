import { readText, writeText } from "@tauri-apps/plugin-clipboard-manager";

export async function copyTextSafe(
  text: string,
): Promise<{ ok: true } | { ok: false; error: string }> {
  try {
    await writeText(text);
    return { ok: true };
  } catch (e) {
    return { ok: false, error: e instanceof Error ? e.message : String(e) };
  }
}

export async function readTextSafe(): Promise<
  { ok: true; text: string } | { ok: false; error: string }
> {
  try {
    const text = (await readText()) ?? "";
    return { ok: true, text };
  } catch (e) {
    return { ok: false, error: e instanceof Error ? e.message : String(e) };
  }
}
