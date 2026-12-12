import { create } from "zustand";

export const inApp = () => "__TAURI_INTERNALS__" in window;

type Phase = "idle" | "checking" | "none" | "available" | "downloading" | "installing" | "error";

interface UpdateState {
  phase: Phase;
  version?: string;
  current?: string;
  notes?: string | null;
  downloaded: number;
  total?: number | null;
  error?: string;
  dismissed: boolean;
  check: () => Promise<void>;
  install: () => Promise<void>;
  dismiss: () => void;
}

interface UpdateInfo {
  version: string;
  current: string;
  notes: string | null;
}

/** Update state shared by the banner and the settings page. */
export const useUpdate = create<UpdateState>((set, get) => ({
  phase: "idle",
  downloaded: 0,
  dismissed: false,
  async check() {
    if (!inApp() || ["checking", "downloading", "installing"].includes(get().phase)) return;
    set({ phase: "checking", error: undefined });
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      const info = await invoke<UpdateInfo | null>("check_update");
      if (info) set({ phase: "available", version: info.version, current: info.current, notes: info.notes, dismissed: false });
      else set({ phase: "none" });
    } catch (e) {
      set({ phase: "error", error: String(e) });
    }
  },
  async install() {
    if (!inApp()) return;
    set({ phase: "downloading", downloaded: 0, total: null, error: undefined });
    const { invoke } = await import("@tauri-apps/api/core");
    const { listen } = await import("@tauri-apps/api/event");
    const stop = await listen<{ downloaded: number; total: number | null }>("update-progress", (e) => {
      const { downloaded, total } = e.payload;
      set({ downloaded, total, phase: total && downloaded >= total ? "installing" : "downloading" });
    });
    try {
      await invoke("install_update");
    } catch (e) {
      set({ phase: "error", error: String(e) });
    } finally {
      stop();
    }
  },
  dismiss: () => set({ dismissed: true }),
}));

/** The running app's version ("" outside the desktop app). */
export async function appVersion(): Promise<string> {
  if (!inApp()) return "";
  const { getVersion } = await import("@tauri-apps/api/app");
  return getVersion();
}
