import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { resetConnection } from "../lib/api";
import { useUi } from "../lib/store";

/** Shown when the shell could not start the service, with the reason it gave. */
export function ServiceDown() {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const conn = useUi((s) => s.conn);
  const error = useUi((s) => s.connError);
  const [copied, setCopied] = useState(false);
  if (conn !== "offline" || !error) return null;

  const retry = () => {
    resetConnection();
    useUi.getState().setConnError(null);
    useUi.getState().setConn("connecting");
    qc.invalidateQueries();
  };
  const copy = async () => {
    await navigator.clipboard.writeText(error);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  return (
    <section className="service-down" role="alert">
      <h3>{t("service.title")}</h3>
      <pre dir="ltr">{error}</pre>
      <p className="muted small">{t("service.hint")}</p>
      <div className="row">
        <button className="primary" onClick={retry}>
          {t("service.retry")}
        </button>
        <button onClick={copy}>{copied ? t("service.copied") : t("service.copy")}</button>
      </div>
    </section>
  );
}
