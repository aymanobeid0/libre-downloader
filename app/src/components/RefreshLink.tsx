import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { ApiError, api } from "../lib/api";
import { useDownloadAction } from "../lib/hooks";
import type { Download } from "../lib/types";

/** Errors that usually mean the link expired (signed or time-limited links). */
export function looksExpired(d: Download): boolean {
  return d.status === "failed" && !!d.error && /\b(401|403|404|410)\b|expired|forbidden|gone/i.test(d.error);
}

/**
 * Give an unfinished download a new link for the same file. The service checks
 * the new link serves the same file and carries on where it stopped.
 */
export function RefreshLink({ download: d, compact }: { download: Download; compact?: boolean }) {
  const { t } = useTranslation();
  const expired = looksExpired(d);
  const [open, setOpen] = useState(false);
  const [url, setUrl] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState(false);
  const save = useDownloadAction((a: { id: number; url: string }) => api.update(a.id, { url: a.url }));

  useEffect(() => {
    setOpen(false);
    setUrl("");
    setError(null);
  }, [d.id]);

  if (d.status === "completed") return null;

  const start = () => {
    setOpen(true);
    setError(null);
    setDone(false);
    // Most people copy the fresh link just before: offer it.
    navigator.clipboard
      ?.readText()
      .then((txt) => {
        const s = txt.trim();
        if (/^(https?|ftp):\/\//i.test(s) && s !== d.url) setUrl((u) => u || s);
      })
      .catch(() => {});
  };

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const link = url.trim();
    if (!/^(https?|ftp):\/\//i.test(link)) {
      setError(t("refresh.notLink"));
      return;
    }
    setError(null);
    save.mutate(
      { id: d.id, url: link },
      {
        onSuccess: () => {
          setOpen(false);
          setUrl("");
          setDone(true);
          setTimeout(() => setDone(false), 3000);
        },
        onError: (err) => {
          if (err instanceof ApiError && err.status === 409) setError(t("refresh.different"));
          else setError(t("refresh.broken", { error: (err as Error).message }));
        },
      },
    );
  };

  if (!open) {
    return (
      <div className={`refresh-link${expired ? " expired" : ""}${compact ? " compact" : ""}`}>
        {expired && <span>{t("refresh.expiredHint")}</span>}
        {done && <span className="ok">{t("refresh.done")}</span>}
        <button className={expired ? "primary" : ""} onClick={start}>
          {t("refresh.button")}
        </button>
      </div>
    );
  }

  return (
    <form className={`refresh-link open${compact ? " compact" : ""}`} onSubmit={submit}>
      <label>
        <span>{t("refresh.label")}</span>
        <input
          dir="ltr"
          autoFocus
          type="url"
          placeholder="https://…"
          value={url}
          onChange={(e) => setUrl(e.target.value)}
        />
      </label>
      <div className="row">
        <button type="submit" className="primary" disabled={save.isPending}>
          {save.isPending ? t("refresh.checking") : t("refresh.save")}
        </button>
        <button type="button" onClick={() => setOpen(false)}>
          {t("details.cancel")}
        </button>
      </div>
      {error && <div className="error-box">{error}</div>}
      <p className="muted small">{t("refresh.help")}</p>
    </form>
  );
}
