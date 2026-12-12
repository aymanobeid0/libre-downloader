import { NavLink } from "react-router";
import { useTranslation } from "react-i18next";
import { CATEGORIES } from "../lib/categories";
import { useDownloads } from "../lib/hooks";
import { matchesFilter, STATE_FILTERS } from "../pages/filters";
import { Icon } from "./icons";

/** Filters as icon tabs across the top: download states, then file categories. */
export function NavBar() {
  const { t } = useTranslation();
  const { data = [] } = useDownloads();
  const count = (f: string) => data.filter((d) => matchesFilter(d, f)).length;

  const tab = (f: string) => {
    const n = count(f);
    return (
      <NavLink key={f} to={`/d/${f}`} className={`nav-tab${f === "failed" && n > 0 ? " alert" : ""}`}>
        <span className="nav-icon">
          <Icon name={f} />
          {n > 0 && <span className="badge">{n}</span>}
        </span>
        <span className="nav-label">{t(`nav.${f}`)}</span>
      </NavLink>
    );
  };

  return (
    <nav className="navbar" aria-label={t("nav.states")}>
      {STATE_FILTERS.map(tab)}
      <span className="nav-sep" />
      {CATEGORIES.map(tab)}
    </nav>
  );
}
