import { NavLink } from "react-router";
import { useTranslation } from "react-i18next";
import { CATEGORIES, categoryOf } from "../lib/categories";
import { displayName } from "../lib/format";
import { useDownloads } from "../lib/hooks";
import { matchesFilter, STATE_FILTERS } from "../pages/filters";

export function Sidebar() {
  const { t } = useTranslation();
  const { data = [] } = useDownloads();
  const count = (f: string) => data.filter((d) => matchesFilter(d, f)).length;

  return (
    <nav className="sidebar">
      <h4>{t("nav.states")}</h4>
      {STATE_FILTERS.map((f) => (
        <NavLink key={f} to={`/d/${f}`} className="nav-item">
          <span>{t(`nav.${f}`)}</span>
          <span className="count">{count(f)}</span>
        </NavLink>
      ))}
      <h4>{t("nav.categories")}</h4>
      {CATEGORIES.map((c) => (
        <NavLink key={c} to={`/d/${c}`} className="nav-item">
          <span>{t(`nav.${c}`)}</span>
          <span className="count">{data.filter((d) => categoryOf(displayName(d)) === c).length}</span>
        </NavLink>
      ))}
      <div className="spacer" />
      <NavLink to="/settings" className="nav-item">
        <span>{t("nav.settings")}</span>
      </NavLink>
    </nav>
  );
}
