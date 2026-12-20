// English is the source language and the key; French follows the device language.
// `?lang=fr` (or `en`) overrides it, so UI checks can render either language.
import { FR } from "./i18n.fr";

export type Locale = "en" | "fr";

function detect(): Locale {
  try {
    const forced = new URLSearchParams(location.search).get("lang");
    if (forced === "fr" || forced === "en") return forced;
  } catch { /* no location outside the browser */ }
  const preferred = typeof navigator === "undefined" ? "" : navigator.languages?.[0] ?? navigator.language ?? "";
  return preferred.toLowerCase().startsWith("fr") ? "fr" : "en";
}

export const locale: Locale = detect();
if (typeof document !== "undefined") document.documentElement.lang = locale;

/** Translates an English string; `{name}` placeholders take `vars`. Missing entries stay English. */
export function t(text: string, vars?: Record<string, string | number>): string {
  const template = locale === "fr" ? FR[text] ?? text : text;
  return vars ? template.replace(/\{(\w+)\}/g, (match: string, key: string) => key in vars ? String(vars[key]) : match) : template;
}

/** Picks the singular or plural English key, then translates it. */
export function plural(count: number, one: string, other: string): string {
  return t(count === 1 ? one : other, { count });
}
