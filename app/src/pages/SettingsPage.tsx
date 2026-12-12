import { useEffect, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { api } from "../lib/api";
import { useTheme, type ThemePref } from "../lib/theme";
import type { Settings } from "../lib/types";

export function SettingsPage() {
  const { t, i18n } = useTranslation();
  const qc = useQueryClient();
  const theme = useTheme();
  const { data } = useQuery({ queryKey: ["settings"], queryFn: api.settings });
  const [form, setForm] = useState<Settings | null>(null);
  const [status, setStatus] = useState<string | null>(null);

  useEffect(() => {
    if (data) setForm(data);
  }, [data]);

  if (!form) return <div className="page muted">…</div>;

  const set = <K extends keyof Settings>(k: K, v: Settings[K]) => setForm({ ...form, [k]: v });
  const save = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      const saved = await api.saveSettings(form);
      qc.setQueryData(["settings"], saved);
      setStatus(t("settings.saved"));
    } catch (err) {
      setStatus(String((err as Error).message));
    }
  };

  return (
    <form className="page settings" onSubmit={save}>
      <h2>{t("settings.title")}</h2>
      <label>
        {t("settings.downloadDir")}
        <input dir="ltr" value={form.download_dir} onChange={(e) => set("download_dir", e.target.value)} />
      </label>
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
      <p className="muted">{t("settings.port", { port: form.port })}</p>
      <div className="dialog-actions">
        <button type="submit" className="primary">
          {t("settings.save")}
        </button>
        {status && <span className="muted">{status}</span>}
      </div>
    </form>
  );
}
