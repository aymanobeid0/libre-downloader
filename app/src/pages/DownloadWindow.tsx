import { RefreshLink } from "../components/RefreshLink";
import { useEffect, useState } from "react";
import { useParams } from "react-router";
import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { openPath, revealItemInDir } from "@tauri-apps/plugin-opener";
import { Confetti } from "../components/Confetti";
import { Icon } from "../components/icons";
import { SegmentBar } from "../components/SegmentBar";
import { api } from "../lib/api";
import { categoryOf } from "../lib/categories";
import { useDaemonEvents } from "../lib/events";
import { bytes, displayName, eta, pctText, percent, speed } from "../lib/format";
import { useDownloadAction, useDownloads } from "../lib/hooks";
import { useUi } from "../lib/store";
import { closeThisWindow } from "../lib/windows";

/** The window for one download: opened when the browser hands one over, or by double-click. */
export function DownloadWindow() {
  useDaemonEvents();
  const { t } = useTranslation();
  const id = Number(useParams().id);
  const { data = [], isLoading } = useDownloads();
  const d = data.find((x) => x.id === id);
  const live = useUi((s) => s.live[id]);
  const conn = useUi((s) => s.conn);
  const celebrate = useUi((s) => !!s.justDone[id]);
  const pause = useDownloadAction(api.pause);
  const resume = useDownloadAction(api.resume);
  const [confirmCancel, setConfirmCancel] = useState(false);

  const segments = useQuery({
    queryKey: ["segments", id, d?.status],
    queryFn: () => api.segments(id),
    enabled: !!d,
    refetchInterval: d?.status === "running" ? 1000 : false,
  });

  const name = d ? displayName(d) : "";
  useEffect(() => {
    if (!d) return;
    const pct = d.status === "completed" ? 100 : percent(d.downloaded, d.total_size);
    document.title = d.status === "running" ? `${Math.floor(pct)}% · ${name}` : name;
  }, [d, name]);

  if (!d) {
    return (
      <div className="dlwin dlwin-empty muted">{isLoading || conn === "connecting" ? "…" : t("window.gone")}</div>
    );
  }

  const cat = categoryOf(name);
  const pct = d.status === "completed" ? 100 : percent(d.downloaded, d.total_size);
  const sep = d.save_dir.includes("\\") ? "\\" : "/";
  const fullPath = d.file_name ? `${d.save_dir.replace(/[\\/]$/, "")}${sep}${d.file_name}` : d.save_dir;
  const running = d.status === "running";
  const done = d.status === "completed";

  return (
    <div className={`dlwin status-${d.status}`}>
      <header className="dlwin-head">
        <span className={`file-icon big tint-${cat}${running ? " pulsing" : ""}${done ? " done" : ""}`}>
          <Icon name={done ? "completed" : cat} size={26} />
          {celebrate && <Confetti />}
        </span>
        <div className="dlwin-title">
          <bdi className="name" title={name}>
            {name}
          </bdi>
          <bdi className="muted url" title={d.url}>
            {d.url}
          </bdi>
        </div>
      </header>

      <div className="dlwin-progress">
        <div className={`bar big ${d.status}`}>
          <span style={{ width: `${pct}%` }} />
        </div>
        <div className="dlwin-pct num">{pctText(pct, done ? 0 : 1)}</div>
      </div>

      <dl className="dlwin-stats">
        <div>
          <dt>{t("window.status")}</dt>
          <dd className={`st ${d.status}`}>{t(`status.${d.status}`)}</dd>
        </div>
        <div>
          <dt>{t("window.downloaded")}</dt>
          <dd className="num">
            {bytes(d.downloaded)} / {bytes(d.total_size)}
          </dd>
        </div>
        <div>
          <dt>{t("list.speed")}</dt>
          <dd className="num">{running ? speed(live?.speed) : "—"}</dd>
        </div>
        <div>
          <dt>{t("list.eta")}</dt>
          <dd className="num">{running ? eta(live?.eta) : "—"}</dd>
        </div>
        <div>
          <dt>{t("window.connections")}</dt>
          <dd className="num">{running ? (live?.connections ?? "—") : "—"}</dd>
        </div>
      </dl>

      <SegmentBar segments={segments.data ?? []} total={d.total_size} />

      {d.error && <div className="error-box">{d.error}</div>}
      <RefreshLink download={d} compact />

      {confirmCancel ? (
        <div className="confirm">
          <span>{t("window.cancelConfirm")}</span>
          <button
            className="danger"
            onClick={() => api.remove(d.id, true).then(closeThisWindow)}
          >
            {t("window.cancelYes")}
          </button>
          <button onClick={() => setConfirmCancel(false)}>{t("details.cancel")}</button>
        </div>
      ) : (
        <footer className="dlwin-actions">
          {done ? (
            <>
              <button className="primary" onClick={() => openPath(fullPath)}>
                {t("window.openFile")}
              </button>
              <button onClick={() => revealItemInDir(fullPath)}>{t("details.openFolder")}</button>
            </>
          ) : (
            <>
              {running || d.status === "queued" ? (
                <button onClick={() => pause.mutate(d.id)}>{t("details.pause")}</button>
              ) : (
                <button className="primary" onClick={() => resume.mutate(d.id)}>
                  {t("details.resume")}
                </button>
              )}
              <button className="danger" onClick={() => setConfirmCancel(true)}>
                {t("window.cancelDownload")}
              </button>
            </>
          )}
          <span className="spacer" />
          <button className="ghost" onClick={() => closeThisWindow()}>
            {done ? t("window.close") : t("window.hide")}
          </button>
        </footer>
      )}
    </div>
  );
}
