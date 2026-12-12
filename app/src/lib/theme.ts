// Light / dark / follow the system. Saved in localStorage; applied as
// data-theme on <html>, which styles.css keys its colours on.

import { create } from "zustand";

export type ThemePref = "system" | "light" | "dark";

const media = window.matchMedia("(prefers-color-scheme: dark)");

function load(): ThemePref {
  const v = localStorage.getItem("theme");
  return v === "light" || v === "dark" ? v : "system";
}

function apply(pref: ThemePref) {
  const dark = pref === "dark" || (pref === "system" && media.matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}

interface ThemeState {
  pref: ThemePref;
  setPref: (p: ThemePref) => void;
}

export const useTheme = create<ThemeState>((set) => ({
  pref: load(),
  setPref: (pref) => {
    localStorage.setItem("theme", pref);
    apply(pref);
    set({ pref });
  },
}));

apply(useTheme.getState().pref);
media.addEventListener("change", () => apply(useTheme.getState().pref));

/** Whether the page is dark right now (after resolving "system"). */
export const isDark = () => document.documentElement.dataset.theme === "dark";
