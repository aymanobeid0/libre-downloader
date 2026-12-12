import { useEffect, useRef, useState } from "react";
import { NavLink, useNavigate, useParams } from "react-router";
import { useTranslation } from "react-i18next";
import { CATEGORIES } from "../lib/categories";
import { useDownloads } from "../lib/hooks";
import { matchesFilter, STATE_FILTERS } from "../pages/filters";
import { Icon } from "./icons";

/** Download states as icon tabs across the top; file categories in one drop-down. */
export function NavBar() {
  const { t } = useTranslation();
  const { data = [] } = useDownloads();
  const count = (f: string) => data.filter((d) => matchesFilter(d, f)).length;

  return (
    <nav className="navbar" aria-label={t("nav.states")}>
      {STATE_FILTERS.map((f) => {
        const n = count(f);
        return (
          <NavLink key={f} to={`/d/${f}`} className={`nav-tab tint-${f}`}>
            <span className="nav-icon">
              <Icon name={f} />
              {n > 0 && (
                <span className="badge" key={n}>
                  {n}
                </span>
              )}
            </span>
            <span className="nav-label">{t(`nav.${f}`)}</span>
          </NavLink>
        );
      })}
      <span className="nav-sep" />
      <CategoryMenu count={count} />
    </nav>
  );
}

function CategoryMenu({ count }: { count: (f: string) => number }) {
  const { t } = useTranslation();
  const { filter } = useParams();
  const navigate = useNavigate();
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const current = CATEGORIES.find((c) => c === filter);

  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent | KeyboardEvent) => {
      if (e instanceof KeyboardEvent ? e.key === "Escape" : !ref.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("mousedown", close);
    document.addEventListener("keydown", close);
    return () => {
      document.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", close);
    };
  }, [open]);

  const tint = current ?? "categories";
  return (
    <div className="nav-menu" ref={ref}>
      <button
        className={`nav-tab tint-${tint}${current ? " active" : ""}`}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
      >
        <span className="nav-icon">
          <Icon name={current ?? "categories"} />
        </span>
        <span className="nav-label">
          {current ? t(`nav.${current}`) : t("nav.categories")} <span className="caret">▾</span>
        </span>
      </button>
      {open && (
        <div className="menu" role="menu">
          {CATEGORIES.map((c) => (
            <button
              key={c}
              role="menuitem"
              className={`menu-item tint-${c}${c === current ? " selected" : ""}`}
              onClick={() => {
                navigate(`/d/${c}`);
                setOpen(false);
              }}
            >
              <span className="file-icon">
                <Icon name={c} size={16} />
              </span>
              <span className="menu-label">{t(`nav.${c}`)}</span>
              <span className="menu-count">{count(c)}</span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
