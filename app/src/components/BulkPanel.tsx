import { useTranslation } from "react-i18next";
import { api } from "../lib/api";
import { useUi } from "../lib/store";
import type { Download } from "../lib/types";
import { bytes } from "../lib/format";
import { useQueryClient } from "@tanstack/react-query";
import { DOWNLOADS_KEY } from "../lib/events";

/** Shown instead of the details when several downloads are selected. */
export function BulkPanel({ items }: { items: Download[] }) {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const canPause = items.filter((d) => d.status === "running" || d.status === "queued");
  const canResume = items.filter((d) => d.status === "paused" || d.status === "failed");
  const total = items.reduce((n, d) => n + (d.total_size ?? 0), 0);

  const run = async (list: Download[], fn: (id: number) => Promise<unknown>) => {
    await Promise.allSettled(list.map((d) => fn(d.id)));
    qc.invalidateQueries({ queryKey: DOWNLOADS_KEY });
  };

  return (
    <section className="details bulk">
      <div className="details-head">
        <div className="details-title">
          <span className="name">{t("bulk.selected", { count: items.length })}</span>
          <span className="muted">{t("bulk.size", { size: bytes(total) })}</span>
        </div>
        <div className="details-actions">
          <button disabled={canPause.length === 0} onClick={() => run(canPause, api.pause)}>
            {t("details.pause")}
          </button>
          <button className="primary" disabled={canResume.length === 0} onClick={() => run(canResume, api.resume)}>
            {t("details.resume")}
          </button>
          <button className="danger" onClick={() => useUi.getState().askDelete(items.map((d) => d.id))}>
            {t("details.delete")}
          </button>
          <button className="ghost" onClick={() => useUi.getState().select(null)}>
            {t("bulk.clear")}
          </button>
        </div>
      </div>
      <p className="muted small">{t("bulk.hint")}</p>
    </section>
  );
}
