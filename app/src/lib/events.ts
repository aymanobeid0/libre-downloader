// Keeps the download list fresh from the daemon's WebSocket events.

import { useEffect } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { eventsUrl, resetConnection } from "./api";
import { useUi } from "./store";
import type { DaemonEvent, Download } from "./types";

export const DOWNLOADS_KEY = ["downloads"] as const;

export function useDaemonEvents() {
  const qc = useQueryClient();

  useEffect(() => {
    let ws: WebSocket | null = null;
    let stopped = false;
    let retry = 500;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const { setConn, setLive } = useUi.getState();

    const patch = (fn: (list: Download[]) => Download[]) =>
      qc.setQueryData<Download[]>(DOWNLOADS_KEY, (old) => (old ? fn(old) : old));

    const onEvent = (ev: DaemonEvent) => {
      switch (ev.type) {
        case "added":
          patch((l) => (l.some((d) => d.id === ev.download.id) ? l : [...l, ev.download]));
          break;
        case "updated": {
          const before = qc.getQueryData<Download[]>(DOWNLOADS_KEY)?.find((d) => d.id === ev.download.id);
          if (ev.download.status === "completed" && before && before.status !== "completed") {
            useUi.getState().markDone(ev.download.id);
          }
          patch((l) => l.map((d) => (d.id === ev.download.id ? ev.download : d)));
          if (ev.download.status !== "running") setLive(ev.download.id, null);
          break;
        }
        case "removed":
          patch((l) => l.filter((d) => d.id !== ev.id));
          setLive(ev.id, null);
          break;
        case "progress":
          patch((l) =>
            l.map((d) =>
              d.id === ev.id ? { ...d, downloaded: ev.downloaded, total_size: ev.total ?? d.total_size } : d,
            ),
          );
          setLive(ev.id, { speed: ev.speed, eta: ev.eta, connections: ev.connections });
          break;
      }
    };

    const open = async () => {
      if (stopped) return;
      try {
        ws = new WebSocket(await eventsUrl());
      } catch {
        setConn("offline");
        schedule();
        return;
      }
      ws.onopen = () => {
        retry = 500;
        setConn("online");
        // Catch up on anything missed while disconnected.
        qc.invalidateQueries({ queryKey: DOWNLOADS_KEY });
      };
      ws.onmessage = (m) => {
        try {
          onEvent(JSON.parse(m.data) as DaemonEvent);
        } catch {
          /* ignore malformed */
        }
      };
      ws.onclose = (e) => {
        setConn("offline");
        // Never opened: the daemon may have stopped, so ask the shell to start it again.
        if (!e.wasClean) resetConnection();
        schedule();
      };
    };
    const schedule = () => {
      if (stopped) return;
      timer = setTimeout(open, retry);
      retry = Math.min(retry * 2, 10_000);
    };

    open();
    return () => {
      stopped = true;
      clearTimeout(timer);
      ws?.close();
    };
  }, [qc]);
}
