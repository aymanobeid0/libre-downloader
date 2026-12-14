import { FolderInput } from "./FolderInput";
import { useEffect, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { api } from "../lib/api";
import { bytes } from "../lib/format";
import type { MediaInfo } from "../lib/types";
import { Icon } from "./icons";
import { DOWNLOADS_KEY } from "../lib/events";
import { useUi } from "../lib/store";
import { openDownloadWindow } from "../lib/windows";

/** Sites whose links are pages with a video, not files: look up qualities right away. */
const VIDEO_SITES =
  /^https?:\/\/([a-z0-9-]+\.)*(youtube\.com|youtu\.be|vimeo\.com|dailymotion\.com|facebook\.com|fb\.watch|instagram\.com|tiktok\.com|twitter\.com|x\.com|twitch\.tv|reddit\.com|soundcloud\.com)\//i;

const linksIn = (text: string) =>
  text
    .split(/\s+/)
    .map((u) => u.trim())
    .filter((u) => /^(https?|ftp):\/\/\S+/i.test(u));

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
  const [media, setMedia] = useState<MediaInfo | null>(null);
  const [mediaFor, setMediaFor] = useState("");
  const [choice, setChoice] = useState(0);
  const [probing, setProbing] = useState(false);
  const ref = useRef<HTMLDialogElement>(null);

  const links = linksIn(urls);
  const single = links.length === 1 && /^https?:/i.test(links[0]) ? links[0] : null;
  const shownMedia = media && mediaFor === single ? media : null;

  const probe = async (url: string) => {
    setProbing(true);
    setError(null);
    setMedia(null);
    setMediaFor(url);
    try {
      const info = await api.probeMedia(url);
      setMedia(info);
      setChoice(0);
    } catch (err) {
      setError(String((err as Error).message ?? err));
    } finally {
      setProbing(false);
    }
  };

  // Video sites: look up the qualities as soon as the link is there.
  useEffect(() => {
    if (!addOpen || !single || !VIDEO_SITES.test(single) || mediaFor === single) return;
    const timer = setTimeout(() => probe(single), 500);
    return () => clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [addOpen, single]);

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
    setMedia(null);
    setMediaFor("");
  };

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    const list = links;
    if (list.length === 0) {
      setError(t("add.invalid"));
      return;
    }
    setBusy(true);
    try {
      let last = null;
      const option = shownMedia?.options[choice];
      for (const url of list) {
        last = await api.add({
          url,
          save_dir: dir.trim() || undefined,
          connections,
          priority,
          paused,
          media_format: option?.format,
          file_name: option?.file_name,
        });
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
        {single && !shownMedia && (
          <button type="button" className="link-button" disabled={probing} onClick={() => probe(single)}>
            <Icon name="video" size={14} />
            {probing ? t("add.probing") : t("add.findVideo")}
          </button>
        )}
        {shownMedia && (
          <div className="media-box">
            <div className="media-title">
              <Icon name="video" size={16} />
              <bdi>{shownMedia.title}</bdi>
            </div>
            <div className="media-options" role="radiogroup">
              {shownMedia.options.map((o, i) => (
                <button
                  type="button"
                  key={o.format}
                  role="radio"
                  aria-checked={choice === i}
                  className={`media-option ${o.kind}${choice === i ? " on" : ""}`}
                  onClick={() => setChoice(i)}
                >
                  <strong>{o.label === "Video" ? t("add.video") : o.label}</strong>
                  <span className="muted small">{o.kind === "audio" ? t("add.audio") : o.ext.toUpperCase()}</span>
                  {o.size ? <span className="muted small">~{bytes(o.size)}</span> : null}
                </button>
              ))}
            </div>
          </div>
        )}
        <label>
          {t("add.saveDir")}
          <FolderInput placeholder={t("add.default")} value={dir} onChange={setDir} />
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
