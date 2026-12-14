import { useEffect, useRef, useState } from "react";
import { NavLink, useNavigate, useParams } from "react-router";
import { useTranslation } from "react-i18next";
import { CATEGORIES } from "../lib/categories";
import { api } from "../lib/api";
import { useDownloads } from "../lib/hooks";
import { useUi } from "../lib/store";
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
      <NavActions />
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

/** Add a link and pause / resume everything, at the end of the bar. */
function NavActions() {
  const { t } = useTranslation();
  const { data = [] } = useDownloads();
  const setAddOpen = useUi((s) => s.setAddOpen);
  const active = data.filter((d) => d.status === "running" || d.status === "queued");
  const stopped = data.filter((d) => d.status === "paused" || d.status === "failed");
  const pausing = active.length > 0;

  return (
    <div className="nav-actions">
      {pausing ? (
        <button className="nav-tab tint-paused" onClick={() => active.forEach((d) => api.pause(d.id))}>
          <span className="nav-icon">
            <Icon name="paused" />
          </span>
          <span className="nav-label">{t("top.pauseAll")}</span>
        </button>
      ) : (
        <button
          className="nav-tab tint-active"
          disabled={stopped.length === 0}
          onClick={() => stopped.forEach((d) => api.resume(d.id))}
        >
          <span className="nav-icon">
            <Icon name="play" />
          </span>
          <span className="nav-label">{t("top.resumeAll")}</span>
        </button>
      )}
      <button className="nav-tab nav-add" onClick={() => setAddOpen(true)}>
        <span className="nav-icon">
          <Icon name="add" />
        </span>
        <span className="nav-label">{t("top.add")}</span>
      </button>
    </div>
  );
}
