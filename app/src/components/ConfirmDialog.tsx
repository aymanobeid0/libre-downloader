import { useEffect, useRef, type ReactNode } from "react";
import { useTranslation } from "react-i18next";

/** A small modal question with a confirm and a cancel button. */
export function ConfirmDialog({
  open,
  title,
  children,
  confirmLabel,
  danger = true,
  busy = false,
  onConfirm,
  onCancel,
}: {
  open: boolean;
  title: string;
  children?: ReactNode;
  confirmLabel: string;
  danger?: boolean;
  busy?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const { t } = useTranslation();
  const ref = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (open && !d.open) d.showModal();
    if (!open && d.open) d.close();
  }, [open]);

  return (
    <dialog
      ref={ref}
      className="dialog confirm-dialog"
      onCancel={(e) => {
        e.preventDefault();
        onCancel();
      }}
      onClick={(e) => {
        // A click on the dimmed backdrop closes it.
        if (e.target === ref.current) onCancel();
      }}
    >
      {open && (
        <form
          method="dialog"
          onSubmit={(e) => {
            e.preventDefault();
            onConfirm();
          }}
        >
          <h3>{title}</h3>
          {children}
          <div className="dialog-actions">
            <button type="submit" className={danger ? "danger solid" : "primary"} disabled={busy}>
              {confirmLabel}
            </button>
            {/* Cancel has the focus, so a stray Enter deletes nothing. */}
            <button type="button" onClick={onCancel} autoFocus>
              {t("details.cancel")}
            </button>
          </div>
        </form>
      )}
    </dialog>
  );
}
