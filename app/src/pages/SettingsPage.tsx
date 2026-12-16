import { useEffect, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { FolderInput } from "../components/FolderInput";
import { Icon } from "../components/icons";
import { toast } from "../lib/toast";
import { api } from "../lib/api";
import { useUi } from "../lib/store";
import { useTheme, type ThemePref } from "../lib/theme";
import { appVersion, inApp, useUpdate } from "../lib/update";
import type { ProxySettings, Schedule, Settings, WhenDone } from "../lib/types";

export function SettingsPage() {
  const { t, i18n } = useTranslation();
  const qc = useQueryClient();
  const theme = useTheme();
  const conn = useUi((s) => s.conn);
  const { data } = useQuery({ queryKey: ["settings"], queryFn: api.settings });
  const [form, setForm] = useState<Settings | null>(null);

  useEffect(() => {
    if (data) setForm(data);
  }, [data]);

  if (!form) {
    // Without the service there is nothing to edit, but updating still works
    // (and may be the fix).
    if (conn === "offline") return <div className="page settings">{inApp() && <AboutCard />}</div>;
    return <div className="page muted">…</div>;
  }

  const set = <K extends keyof Settings>(k: K, v: Settings[K]) => setForm({ ...form, [k]: v });
  const setSched = (p: Partial<Schedule>) => set("schedule", { ...form.schedule, ...p });
  const setProxy = (p: Partial<ProxySettings>) => set("proxy", { ...form.proxy, ...p });
  const days = t("daysShort", { returnObjects: true }) as string[];
  const toggleDay = (d: number) => {
    const has = form.schedule.days.includes(d);
    setSched({ days: has ? form.schedule.days.filter((x) => x !== d) : [...form.schedule.days, d].sort() });
  };

  const save = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      const saved = await api.saveSettings(form);
      qc.setQueryData(["settings"], saved);
      toast(t("settings.saved"));
    } catch (err) {
      toast(String((err as Error).message), false);
    }
  };

  return (
    <form className="page settings" onSubmit={save}>
      <h2>{t("settings.title")}</h2>

      <section className="card tint-all">
        <h3>
          <span className="file-icon">
            <Icon name="active" size={16} />
          </span>
          {t("settings.general")}
        </h3>
        <label>
          {t("settings.downloadDir")}
          <FolderInput value={form.download_dir} onChange={(v) => set("download_dir", v)} />
        </label>
        <div className="form-row three">
          <label>
            {t("settings.maxParallel")}
            <input
              type="number"
              min={1}
              max={20}
              value={form.max_parallel}
              onChange={(e) => set("max_parallel", Math.max(1, Number(e.target.value) || 1))}
            />
          </label>
          <label>
            {t("settings.connections")}
            <input
              type="number"
              min={1}
              max={32}
              value={form.connections}
              onChange={(e) => set("connections", Math.min(32, Math.max(1, Number(e.target.value) || 1)))}
            />
          </label>
          <label>
            {t("settings.speedLimit")}
            <input
              type="number"
              min={0}
              value={Math.round(form.speed_limit / 1024)}
              onChange={(e) => set("speed_limit", Math.max(0, Number(e.target.value) || 0) * 1024)}
            />
          </label>
        </div>
      </section>

      <section className="card tint-queued">
        <h3>
          <span className="file-icon">
            <Icon name="queued" size={16} />
          </span>
          {t("settings.schedule")}
        </h3>
        <label className="check">
          <input
            type="checkbox"
            checked={form.schedule.enabled}
            onChange={(e) => setSched({ enabled: e.target.checked })}
          />
          {t("settings.scheduleOn")}
        </label>
        <div className={`collapsible${form.schedule.enabled ? " open" : ""}`}>
          <div className="collapsible-inner">
            <p className="muted small">{t("settings.scheduleHint")}</p>
            <div className="form-row">
              <label>
                {t("settings.start")}
                <input type="time" value={form.schedule.start} onChange={(e) => setSched({ start: e.target.value })} />
              </label>
              <label>
                {t("settings.stop")}
                <input
                  type="time"
                  value={form.schedule.stop}
                  title={t("settings.stopHint")}
                  onChange={(e) => setSched({ stop: e.target.value })}
                />
              </label>
            </div>
            <div className="field">
              <span>
                {t("settings.days")}{" "}
                {form.schedule.days.length === 0 && <span className="muted">({t("settings.everyDay")})</span>}
              </span>
              <div className="chips">
                {days.map((name, d) => (
                  <button
                    type="button"
                    key={d}
                    className={`chip${form.schedule.days.includes(d) ? " on" : ""}`}
                    onClick={() => toggleDay(d)}
                  >
                    {name}
                  </button>
                ))}
              </div>
            </div>
            <label>
              {t("settings.whenDone")}
              <select
                value={form.schedule.when_done}
                onChange={(e) => setSched({ when_done: e.target.value as WhenDone })}
              >
                <option value="nothing">{t("settings.nothing")}</option>
                <option value="sleep">{t("settings.sleep")}</option>
                <option value="shutdown">{t("settings.shutdown")}</option>
              </select>
            </label>
          </div>
        </div>
      </section>

      <section className="card tint-programs">
        <h3>
          <span className="file-icon">
            <Icon name="programs" size={16} />
          </span>
          {t("settings.proxy")}
        </h3>
        <div className="segmented">
          {(["system", "none", "manual"] as const).map((m) => (
            <button
              type="button"
              key={m}
              className={form.proxy.mode === m ? "on" : ""}
              onClick={() => setProxy({ mode: m })}
            >
              {t(`settings.proxy${m[0].toUpperCase()}${m.slice(1)}`)}
            </button>
          ))}
        </div>
        <div className={`collapsible${form.proxy.mode === "manual" ? " open" : ""}`}>
          <div className="collapsible-inner">
            <label>
              {t("settings.proxyUrl")}
              <input
                dir="ltr"
                placeholder="socks5://127.0.0.1:1080"
                value={form.proxy.url}
                onChange={(e) => setProxy({ url: e.target.value })}
              />
            </label>
            <p className="muted small">{t("settings.proxyHint")}</p>
          </div>
        </div>
      </section>

      <section className="card tint-video">
        <h3>
          <span className="file-icon">
            <Icon name="sun" size={16} />
          </span>
          {t("settings.appearance")}
        </h3>
        <div className="form-row">
          <label>
            {t("settings.language")}
            <select value={i18n.language} onChange={(e) => i18n.changeLanguage(e.target.value)}>
              <option value="ar">العربية</option>
              <option value="en">English</option>
            </select>
          </label>
          <label>
            {t("theme.theme")}
            <select value={theme.pref} onChange={(e) => theme.setPref(e.target.value as ThemePref)}>
              <option value="system">{t("theme.system")}</option>
              <option value="light">{t("theme.light")}</option>
              <option value="dark">{t("theme.dark")}</option>
            </select>
          </label>
        </div>
      </section>

      {inApp() && <ExtensionCard />}
      {inApp() && <AboutCard />}

      <p className="muted small">{t("settings.port", { port: form.port })}</p>
      <div className="dialog-actions sticky-actions">
        <button type="submit" className="primary">
          {t("settings.save")}
        </button>
      </div>
    </form>
  );
}

/** The Firefox add-on (signed by Mozilla) is attached to every release. */
const RELEASES = "https://github.com/aymanobeid0/libre-downloader/releases/latest";

function ExtensionCard() {
  const { t } = useTranslation();
  const [dir, setDir] = useState("");
  useEffect(() => {
    import("@tauri-apps/api/core").then(({ invoke }) => invoke<string>("extension_dir").then(setDir, () => {}));
  }, []);
  if (!dir) return null;
  return (
    <section className="card tint-documents">
      <h3>
        <span className="file-icon">
          <Icon name="all" size={16} />
        </span>
        {t("ext.title")}
      </h3>
      <ol className="steps small">
        <li>{t("ext.step1")}</li>
        <li>{t("ext.step2")}</li>
        <li>{t("ext.step3")}</li>
      </ol>
      <code className="path" dir="ltr">
        {dir}
      </code>
      <div className="row-actions">
        <button type="button" onClick={() => navigator.clipboard.writeText(dir).then(() => toast(t("ext.copied")))}>
          {t("ext.copy")}
        </button>
        <button type="button" onClick={() => import("@tauri-apps/plugin-opener").then((o) => o.openPath(dir))}>
          {t("details.openFolder")}
        </button>
      </div>
      <p className="muted small">{t("ext.auto")}</p>
      <p className="small">{t("ext.firefox")}</p>
      <div className="row-actions">
        <button type="button" onClick={() => import("@tauri-apps/plugin-opener").then((o) => o.openUrl(RELEASES))}>
          {t("ext.firefoxGet")}
        </button>
      </div>
    </section>
  );
}

function AboutCard() {
  const { t } = useTranslation();
  const u = useUpdate();
  const [version, setVersion] = useState("");
  useEffect(() => {
    appVersion().then(setVersion);
  }, []);
  const busy = u.phase === "checking" || u.phase === "downloading" || u.phase === "installing";
  return (
    <section className="card tint-programs">
      <h3>
        <span className="file-icon">
          <Icon name="active" size={16} />
        </span>
        {t("update.about")}
      </h3>
      <p>
        Libre Downloader · <bdi>{t("update.version", { version })}</bdi>
      </p>
      <div className="dialog-actions">
        {u.phase === "available" ? (
          <button type="button" className="primary" onClick={() => u.install()}>
            {t("update.install")} ({u.version})
          </button>
        ) : (
          <button type="button" disabled={busy} onClick={() => u.check()}>
            {u.phase === "checking" ? t("update.checking") : t("update.check")}
          </button>
        )}
        {u.phase === "none" && <span className="save-status ok">{t("update.none")}</span>}
        {u.phase === "error" && <span className="save-status bad">{t("update.failed", { error: u.error })}</span>}
      </div>
      <p className="muted small">{t("update.hint")}</p>
    </section>
  );
}
