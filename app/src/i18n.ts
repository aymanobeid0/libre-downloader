import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import ar from "./locales/ar.json";
import en from "./locales/en.json";

export const LANGS = ["ar", "en"] as const;
export type Lang = (typeof LANGS)[number];

const saved = localStorage.getItem("lang");
const initial: Lang = saved === "en" || saved === "ar" ? saved : "ar";

function applyDir(lang: string) {
  document.documentElement.lang = lang;
  document.documentElement.dir = lang === "ar" ? "rtl" : "ltr";
  // The tray menu lives in the shell; keep its language in step.
  if ("__TAURI_INTERNALS__" in window) invoke("set_language", { lang }).catch(() => {});
}

i18n.use(initReactI18next).init({
  resources: { ar: { translation: ar }, en: { translation: en } },
  lng: initial,
  fallbackLng: "en",
  interpolation: { escapeValue: false },
});
applyDir(initial);

i18n.on("languageChanged", (lng) => {
  localStorage.setItem("lang", lng);
  applyDir(lng);
});

export default i18n;
