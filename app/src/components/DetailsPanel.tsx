import { useEffect, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { revealItemInDir, openPath } from "@tauri-apps/plugin-opener";
import { api } from "../lib/api";
import { bytes, displayName, eta, pctText, percent, speed } from "../lib/format";
import { useDownloadAction } from "../lib/hooks";
import { useUi } from "../lib/store";
import type { Download } from "../lib/types";
import { RefreshLink } from "./RefreshLink";
import { SegmentBar } from "./SegmentBar";

export function DetailsPanel({ download: d }: { download: Download | undefined }) {
  const { t } = useTranslation();
  const live = useUi((s) => (d ? s.live[d.id] : undefined));
  const select = useUi((s) => s.select);
  const pause = useDownloadAction(api.pause);
  const resume = useDownloadAction(api.resume);
  const update = useDownloadAction((a: { id: number; limit: number }) => api.update(a.id, { speed_limit: a.limit }));
  const remove = useDownloadAction((a: { id: number; file: boolean }) => api.remove(a.id, a.file));
  const [confirm, setConfirm] = useState(false);
  const [deleteFile, setDeleteFile] = useState(false);
  const [limit, setLimit] = useState("");

  useEffect(() => {
    setConfirm(false);
    setDeleteFile(false);
    setLimit(d?.speed_limit ? String(Math.round(d.speed_limit / 1024)) : "");
  }, [d?.id, d?.speed_limit]);

  const segments = useQuery({
    queryKey: ["segments", d?.id, d?.status],
    queryFn: () => api.segments(d!.id),
    enabled: !!d,
    refetchInterval: d?.status === "running" ? 1000 : false,
  });

  if (!d) return <section className="details placeholder muted">{t("details.selectHint")}</section>;

  const sep = d.save_dir.includes("\\") ? "\\" : "/";
  const fullPath = d.file_name ? `${d.save_dir.replace(/[\\/]$/, "")}${sep}${d.file_name}` : d.save_dir;
  const canPause = d.status === "running" || d.status === "queued";
  const canResume = d.status === "paused" || d.status === "failed";
  const pct = d.status === "completed" ? 100 : percent(d.downloaded, d.total_size);

  return (
    <section className="details">
      <div className="details-head">
        <div className="details-title">
          <bdi className="name">{displayName(d)}</bdi>
          <span className="muted">
            {t(`status.${d.status}`)} · {bytes(d.downloaded)} / {bytes(d.total_size)} ({pctText(pct, 1)})
            {d.status === "running" && live && (
              <>
                {" "}· {speed(live.speed)} · {eta(live.eta)} · {t("details.connections", { count: live.connections })}
              </>
            )}
          </span>
        </div>
        <div className="details-actions">
          {canPause && <button onClick={() => pause.mutate(d.id)}>{t("details.pause")}</button>}
          {canResume && (
            <button className="primary" onClick={() => resume.mutate(d.id)}>
              {t("details.resume")}
            </button>
          )}
          <button
            onClick={() =>
              d.status === "completed" && d.file_name ? revealItemInDir(fullPath) : openPath(d.save_dir)
            }
          >
            {t("details.openFolder")}
          </button>
          <button className="danger" onClick={() => setConfirm(true)}>
            {t("details.delete")}
          </button>
        </div>
      </div>

      <div className="seg-label muted">
        {t("details.segments")} ({segments.data?.length ?? 0})
      </div>
      <SegmentBar segments={segments.data ?? []} total={d.total_size} />

      {d.error && (
        <div className="error-box">
          {t("details.error")}: {d.error}
        </div>
      )}
      <RefreshLink download={d} />

      <dl className="meta">
        <dt>{t("details.saveTo")}</dt>
        <dd>
          <bdi>{fullPath}</bdi>
        </dd>
        <dt>{t("details.link")}</dt>
        <dd className="url">
          <bdi>{d.url}</bdi>
        </dd>
        <dt>{t("details.speedLimit")}</dt>
        <dd className="inline-form">
          <input
            type="number"
            min={0}
            placeholder={t("details.noLimit")}
            value={limit}
            onChange={(e) => setLimit(e.target.value)}
          />
          <span className="muted">{t("details.kbps")}</span>
          <button onClick={() => update.mutate({ id: d.id, limit: Math.max(0, Number(limit) || 0) * 1024 })}>
            {t("details.apply")}
          </button>
        </dd>
      </dl>

      {confirm && (
        <div className="confirm">
          <span>{t("details.deleteConfirm")}</span>
          <label>
            <input type="checkbox" checked={deleteFile} onChange={(e) => setDeleteFile(e.target.checked)} />
            {t("details.deleteFile")}
          </label>
          <button
            className="danger"
            onClick={() => remove.mutate({ id: d.id, file: deleteFile }, { onSuccess: () => select(null) })}
          >
            {t("details.delete")}
          </button>
          <button onClick={() => setConfirm(false)}>{t("details.cancel")}</button>
        </div>
      )}
    </section>
  );
}
