import { useToast } from "../lib/toast";

export function Toaster() {
  const toasts = useToast((s) => s.toasts);
  return (
    <div className="toaster" aria-live="polite">
      {toasts.map((t) => (
        <div key={t.id} className={`toast ${t.ok ? "ok" : "bad"}`} role={t.ok ? "status" : "alert"}>
          <span className="toast-icon">{t.ok ? "✓" : "!"}</span>
          {t.text}
        </div>
      ))}
    </div>
  );
}
