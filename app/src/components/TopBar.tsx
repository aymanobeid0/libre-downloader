import { NavLink } from "react-router";
import { useTranslation } from "react-i18next";
import { Icon } from "./icons";
import { isDark, useTheme } from "../lib/theme";

export function TopBar() {
  const { t, i18n } = useTranslation();
  const { pref, setPref } = useTheme();
  const dark = pref === "dark" || (pref === "system" && isDark());

  return (
    <header className="topbar">
      <div className="brand">
        <Logo />
        <span>{t("app.name")}</span>
      </div>
      <div className="top-actions">
        <button className="ghost" onClick={() => i18n.changeLanguage(i18n.language === "ar" ? "en" : "ar")}>
          {t("top.lang")}
        </button>
        <button
          className="icon-btn"
          title={t(dark ? "theme.toLight" : "theme.toDark")}
          aria-label={t(dark ? "theme.toLight" : "theme.toDark")}
          onClick={() => setPref(dark ? "light" : "dark")}
        >
          <Icon name={dark ? "sun" : "moon"} />
        </button>
        <NavLink to="/settings" className="icon-btn" title={t("nav.settings")} aria-label={t("nav.settings")}>
          <Icon name="settings" />
        </NavLink>
      </div>
    </header>
  );
}

function Logo() {
  return (
    <svg width="22" height="22" viewBox="0 0 24 24" aria-hidden="true">
      <rect x="1" y="1" width="22" height="22" rx="6" fill="var(--accent)" />
      <path d="M12 5v9m0 0-4-4m4 4 4-4M7 18h10" stroke="#fff" strokeWidth="2.2" fill="none" strokeLinecap="round" />
    </svg>
  );
}
