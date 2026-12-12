import { useTranslation } from "react-i18next";
import { speed } from "../lib/format";
import { useDownloads } from "../lib/hooks";
import { useUi } from "../lib/store";
import { useQuery } from "@tanstack/react-query";
import { api } from "../lib/api";
import { scheduleAllows } from "../lib/schedule";

export function StatusBar() {
  const { t } = useTranslation();
  const { data = [] } = useDownloads();
  const { live, conn } = useUi();
  const running = data.filter((d) => d.status === "running");
  const total = running.reduce((sum, d) => sum + (live[d.id]?.speed ?? 0), 0);
  const queued = data.filter((d) => d.status === "queued").length;
  const { data: settings } = useQuery({ queryKey: ["settings"], queryFn: api.settings, refetchInterval: 60_000 });
  const waiting = settings && queued > 0 && !scheduleAllows(settings.schedule);

  return (
    <footer className="statusbar">
      <span>
        {t("bar.speed")}: <b className="num">{speed(total)}</b>
      </span>
      <span>{t("bar.active", { count: running.length })}</span>
      <span>{t("bar.queued", { count: queued })}</span>
      {waiting && <span className="sched-chip">⏰ {t("bar.waiting", { time: settings.schedule.start })}</span>}
      <span className="spacer" />
      <span className={`conn ${conn}`}>
        <span className="dot" /> {t(`bar.${conn}`)}
      </span>
    </footer>
  );
}
