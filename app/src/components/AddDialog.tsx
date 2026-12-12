import { useEffect, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { api } from "../lib/api";
import { DOWNLOADS_KEY } from "../lib/events";
import { useUi } from "../lib/store";
import { openDownloadWindow } from "../lib/windows";

export function AddDialog() {
  const { t } = useTranslation();
  const { addOpen, setAddOpen, select } = useUi();
  const qc = useQueryClient();
  const [urls, setUrls] = useState("");
  const [dir, setDir] = useState("");
  const [connections, setConnections] = useState(8);
  const [priority, setPriority] = useState(0);
  const [paused, setPaused] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const ref = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    if (addOpen) {
      setError(null);
      ref.current?.showModal();
      // Prefill from the clipboard when it holds a link.
      navigator.clipboard
        ?.readText()
        .then((txt) => {
          if (/^(https?|ftp):\/\//i.test(txt.trim())) setUrls((u) => u || txt.trim());
        })
        .catch(() => {});
    } else {
      ref.current?.close();
    }
  }, [addOpen]);

  const close = () => {
    setAddOpen(false);
    setUrls("");
  };

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    const list = urls
      .split(/\s+/)
      .map((u) => u.trim())
      .filter((u) => /^(https?|ftp):\/\/\S+/i.test(u));
    if (list.length === 0) {
      setError(t("add.invalid"));
      return;
    }
    setBusy(true);
    try {
      let last = null;
      for (const url of list) {
        last = await api.add({ url, save_dir: dir.trim() || undefined, connections, priority, paused });
      }
      await qc.invalidateQueries({ queryKey: DOWNLOADS_KEY });
      if (last) select(last.id);
      // One link: show its own progress window, like a browser hand-over.
      if (last && list.length === 1 && !paused) openDownloadWindow(last.id);
      close();
    } catch (err) {
      setError(String((err as Error).message ?? err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <dialog ref={ref} className="dialog" onClose={close}>
      <form onSubmit={submit}>
        <h3>{t("add.title")}</h3>
        <label>
          {t("add.urls")}
          <textarea rows={4} dir="ltr" value={urls} onChange={(e) => setUrls(e.target.value)} autoFocus />
        </label>
        <label>
          {t("add.saveDir")}
          <input dir="ltr" placeholder={t("add.default")} value={dir} onChange={(e) => setDir(e.target.value)} />
        </label>
        <div className="form-row">
          <label>
            {t("add.connections")}
            <input
              type="number"
              min={1}
              max={32}
              value={connections}
              onChange={(e) => setConnections(Math.min(32, Math.max(1, Number(e.target.value) || 1)))}
            />
          </label>
          <label>
            {t("add.priority")}
            <select value={priority} onChange={(e) => setPriority(Number(e.target.value))}>
              <option value={10}>{t("add.high")}</option>
              <option value={0}>{t("add.normal")}</option>
              <option value={-10}>{t("add.low")}</option>
            </select>
          </label>
        </div>
        <label className="check">
          <input type="checkbox" checked={paused} onChange={(e) => setPaused(e.target.checked)} />
          {t("add.paused")}
        </label>
        {error && <div className="error-box">{error}</div>}
        <div className="dialog-actions">
          <button type="submit" className="primary" disabled={busy}>
            {t("add.submit")}
          </button>
          <button type="button" onClick={close}>
            {t("add.cancel")}
          </button>
        </div>
      </form>
    </dialog>
  );
}
