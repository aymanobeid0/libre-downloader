import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { useUpdate } from "../lib/update";
import { bytes, pctText } from "../lib/format";

/** Checks for a new version shortly after start and offers it. */
export function UpdateBanner() {
  const { t } = useTranslation();
  const u = useUpdate();

  useEffect(() => {
    const timer = setTimeout(() => useUpdate.getState().check(), 4000);
    return () => clearTimeout(timer);
  }, []);

  const busy = u.phase === "downloading" || u.phase === "installing";
  if (!(u.phase === "available" && !u.dismissed) && !busy && !(u.phase === "error" && u.version)) return null;

  const pct = u.total ? (u.downloaded / u.total) * 100 : 0;
  return (
    <div className="update-banner" role="status">
      <span className="update-dot" />
      {u.phase === "available" && (
        <>
          <span>{t("update.available", { version: u.version })}</span>
          <button className="primary" onClick={() => u.install()}>
            {t("update.install")}
          </button>
          <button onClick={() => u.dismiss()}>{t("update.later")}</button>
        </>
      )}
      {u.phase === "downloading" && (
        <>
          <span>
            {t("update.downloading")} {u.total ? `${pctText(pct)} · ${bytes(u.total)}` : bytes(u.downloaded)}
          </span>
          <span className="bar running">
            <span style={{ width: `${pct}%` }} />
          </span>
        </>
      )}
      {u.phase === "installing" && <span>{t("update.installing")}</span>}
      {u.phase === "error" && (
        <>
          <span className="bad">{t("update.failed", { error: u.error })}</span>
          <button onClick={() => u.install()}>{t("update.retry")}</button>
          <button onClick={() => u.dismiss()}>{t("update.later")}</button>
        </>
      )}
    </div>
  );
}
