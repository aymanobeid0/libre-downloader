import { useEffect, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { api } from "../lib/api";
import { DOWNLOADS_KEY } from "../lib/events";
import { useDownloads } from "../lib/hooks";
import { useUi } from "../lib/store";
import { displayName } from "../lib/format";
import { toast } from "../lib/toast";
import { ConfirmDialog } from "./ConfirmDialog";

/** "Delete these downloads?" for one or many, opened with useUi().askDelete. */
export function DeleteDialog() {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const ids = useUi((s) => s.deleting);
  const { data = [] } = useDownloads();
  const [withFiles, setWithFiles] = useState(false);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (ids) setWithFiles(false);
  }, [ids]);

  const close = () => useUi.getState().askDelete(null);
  const items = data.filter((d) => ids?.includes(d.id));
  const one = items.length === 1 ? items[0] : undefined;

  const confirm = async () => {
    if (!ids) return;
    setBusy(true);
    const results = await Promise.allSettled(ids.map((id) => api.remove(id, withFiles)));
    setBusy(false);
    await qc.invalidateQueries({ queryKey: DOWNLOADS_KEY });
    useUi.getState().select(null);
    close();
    const failed = results.filter((r) => r.status === "rejected").length;
    if (failed) toast(t("delete.someFailed", { count: failed }), false);
    else toast(t("delete.done", { count: ids.length }));
  };

  return (
    <ConfirmDialog
      open={!!ids}
      title={one ? t("delete.one") : t("delete.many", { count: ids?.length ?? 0 })}
      confirmLabel={t("details.delete")}
      busy={busy}
      onConfirm={confirm}
      onCancel={close}
    >
      {one && (
        <p className="confirm-name">
          <bdi>{displayName(one)}</bdi>
        </p>
      )}
      <label className="check">
        <input type="checkbox" checked={withFiles} onChange={(e) => setWithFiles(e.target.checked)} />
        {t("details.deleteFile")}
      </label>
    </ConfirmDialog>
  );
}
