import { invoke } from "@tauri-apps/api/core";

/** Open (or bring forward) the small window for one download. */
export function openDownloadWindow(id: number) {
  if ("__TAURI_INTERNALS__" in window) invoke("open_download_window", { id }).catch(() => {});
  else window.open(`#/download/${id}`, `dl-${id}`, "width=560,height=400");
}

/** Close the window this page runs in. */
export async function closeThisWindow() {
  if ("__TAURI_INTERNALS__" in window) {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow().close();
  } else {
    window.close();
  }
}
