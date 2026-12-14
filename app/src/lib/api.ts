// Client for the ld-daemon local API. The desktop shell tells us where the
// daemon listens and the token (see src-tauri `connection` command).

import { invoke } from "@tauri-apps/api/core";
import { useUi } from "./store";
import type { AddDownload, Download, MediaInfo, SegmentView, Settings, UpdateDownload } from "./types";

export interface Connection {
  base_url: string; // e.g. http://127.0.0.1:47615
  token: string;
}

let conn: Promise<Connection> | null = null;

/** Ask the desktop shell for the daemon address (it starts the daemon if needed). */
export function connect(): Promise<Connection> {
  if (!conn) {
    conn = import.meta.env.VITE_LD_TOKEN
      ? Promise.resolve({
          base_url: import.meta.env.VITE_LD_URL ?? "http://127.0.0.1:47615",
          token: import.meta.env.VITE_LD_TOKEN,
        })
      : invoke<Connection>("connection");
    conn.then(
      () => useUi.getState().setConnError(null),
      (e) => {
        useUi.getState().setConnError(String((e as Error)?.message ?? e));
        resetConnection();
      },
    );
  }
  return conn;
}

/** Forget the cached address so the next call asks the shell again (which restarts a stopped daemon). */
export function resetConnection() {
  conn = null;
}


export class ApiError extends Error {
  constructor(
    public status: number,
    message: string,
  ) {
    super(message);
  }
}

async function call<T>(method: string, path: string, body?: unknown): Promise<T> {
  const c = await connect();
  const res = await fetch(`${c.base_url}/v1${path}`, {
    method,
    headers: {
      Authorization: `Bearer ${c.token}`,
      ...(body === undefined ? {} : { "Content-Type": "application/json" }),
    },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!res.ok) {
    let msg = res.statusText;
    try {
      msg = (await res.json()).error ?? msg;
    } catch {
      /* not JSON */
    }
    throw new ApiError(res.status, msg);
  }
  return res.status === 204 ? (undefined as T) : ((await res.json()) as T);
}

export const api = {
  list: () => call<Download[]>("GET", "/downloads"),
  add: (req: AddDownload) => call<Download>("POST", "/downloads", req),
  update: (id: number, u: UpdateDownload) => call<Download>("PATCH", `/downloads/${id}`, u),
  pause: (id: number) => call<Download>("POST", `/downloads/${id}/pause`),
  resume: (id: number) => call<Download>("POST", `/downloads/${id}/resume`),
  remove: (id: number, deleteFile: boolean) =>
    call<void>("DELETE", `/downloads/${id}?delete_file=${deleteFile}`),
  segments: (id: number) => call<SegmentView[]>("GET", `/downloads/${id}/segments`),
  settings: () => call<Settings>("GET", "/settings"),
  saveSettings: (s: Settings) => call<Settings>("PUT", "/settings", s),
  probeMedia: (url: string) => call<MediaInfo>("POST", "/media/probe", { url }),
};

/** WebSocket URL for live events (browsers can't set headers, so the token goes in the query). */
export async function eventsUrl(): Promise<string> {
  const c = await connect();
  return `${c.base_url.replace(/^http/, "ws")}/v1/events?token=${encodeURIComponent(c.token)}`;
}
