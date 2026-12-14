import { useTranslation } from "react-i18next";
import { bytes, displayName, eta, pctText, percent, speed } from "../lib/format";
import { useUi } from "../lib/store";
import type { Download } from "../lib/types";
import { categoryOf } from "../lib/categories";
import { Icon } from "./icons";
import { openDownloadWindow } from "../lib/windows";

export function DownloadList({ items }: { items: Download[] }) {
  const { t } = useTranslation();
  const { selection, select, toggle, selectRange, live, justDone } = useUi();
  const visible = items.map((d) => d.id);

  if (items.length === 0) {
    return (
      <div className="empty-state">
        <p>{t("list.empty")}</p>
        <p className="muted">{t("list.emptyHint")}</p>
      </div>
    );
  }

  return (
    <div className="list" role="table">
      <div className="row head" role="row">
        <span>{t("list.file")}</span>
        <span>{t("list.size")}</span>
        <span>{t("list.progress")}</span>
        <span>{t("list.speed")}</span>
        <span>{t("list.eta")}</span>
      </div>
      {items.map((d, i) => {
        const l = live[d.id];
        const pct = d.status === "completed" ? 100 : percent(d.downloaded, d.total_size);
        return (
          <div
            key={d.id}
            role="row"
            aria-selected={selection.includes(d.id)}
            className={`row${selection.includes(d.id) ? " selected" : ""}${justDone[d.id] ? " just-done" : ""}`}
            style={{ "--i": Math.min(i, 12) } as React.CSSProperties}
            onClick={(e) => {
              if (e.shiftKey) selectRange(d.id, visible);
              else if (e.ctrlKey || e.metaKey) toggle(d.id);
              else select(d.id);
            }}
            onMouseDown={(e) => {
              // Shift+click selects rows, not text.
              if (e.shiftKey) e.preventDefault();
            }}
            onDoubleClick={() => openDownloadWindow(d.id)}
          >
            <span className="name" title={displayName(d)}>
              <span className={`file-icon tint-${categoryOf(displayName(d))}`}>
                <Icon name={categoryOf(displayName(d))} size={16} />
                <span className={`dot ${d.status}`} />
              </span>
              <bdi>{displayName(d)}</bdi>
            </span>
            <span className="num">{bytes(d.total_size)}</span>
            <span className="progress-cell">
              <span className={`bar ${d.status}`}>
                <span style={{ width: `${pct}%` }} />
              </span>
              <span className="num small">
                {d.status === "running" || d.status === "completed" ? pctText(pct) : t(`status.${d.status}`)}
              </span>
            </span>
            <span className="num">{d.status === "running" ? speed(l?.speed) : "—"}</span>
            <span className="num">{d.status === "running" ? eta(l?.eta) : "—"}</span>
          </div>
        );
      })}
    </div>
  );
}
