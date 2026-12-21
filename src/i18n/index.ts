import { usePrismStore } from "../store/usePrismStore";
import { en, type TranslationDict } from "./en";
import { ru } from "./ru";

export type AppLang = "en" | "ru";

const DICTS: Record<AppLang, TranslationDict> = { en, ru };

export function useI18n(): { t: TranslationDict; lang: AppLang } {
  const raw = usePrismStore((s) => s.snapshot?.settings.interface.language);
  const lang: AppLang = raw === "ru" ? "ru" : "en";
  return { t: DICTS[lang], lang };
}
