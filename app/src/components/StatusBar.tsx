import { useTranslation } from "react-i18next";
import { speed } from "../lib/format";
import { useDownloads } from "../lib/hooks";
import { useUi } from "../lib/store";

export function StatusBar() {
  const { t } = useTranslation();
  const { data = [] } = useDownloads();
  const { live, conn } = useUi();
  const running = data.filter((d) => d.status === "running");
  const total = running.reduce((sum, d) => sum + (live[d.id]?.speed ?? 0), 0);

  return (
    <footer className="statusbar">
      <span>
        {t("bar.speed")}: <b className="num">{speed(total)}</b>
      </span>
      <span>{t("bar.active", { count: running.length })}</span>
      <span>{t("bar.queued", { count: data.filter((d) => d.status === "queued").length })}</span>
      <span className="spacer" />
      <span className={`conn ${conn}`}>
        <span className="dot" /> {t(`bar.${conn}`)}
      </span>
    </footer>
  );
}
