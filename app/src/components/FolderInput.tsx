import { useTranslation } from "react-i18next";
import { inApp } from "../lib/update";

/** A folder path box with a "Browse…" button that opens the system folder picker. */
export function FolderInput({
  value,
  onChange,
  placeholder,
}: {
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
}) {
  const { t } = useTranslation();
  const browse = async () => {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({ directory: true, defaultPath: value || undefined, title: t("folder.pick") });
    if (typeof picked === "string") onChange(picked);
  };
  return (
    <span className="folder-input">
      <input dir="ltr" placeholder={placeholder} value={value} onChange={(e) => onChange(e.target.value)} />
      {inApp() && (
        <button type="button" onClick={browse}>
          {t("folder.browse")}
        </button>
      )}
    </span>
  );
}
