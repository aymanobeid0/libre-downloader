import { create } from "zustand";

export interface Live {
  speed: number;
  eta: number | null;
  connections: number;
}

export type ConnState = "connecting" | "online" | "offline";

interface UiState {
  selectedId: number | null;
  select: (id: number | null) => void;
  addOpen: boolean;
  setAddOpen: (open: boolean) => void;
  /** Live numbers from progress events, per running download. */
  live: Record<number, Live>;
  setLive: (id: number, l: Live | null) => void;
  conn: ConnState;
  setConn: (c: ConnState) => void;
}

export const useUi = create<UiState>((set) => ({
  selectedId: null,
  select: (selectedId) => set({ selectedId }),
  addOpen: false,
  setAddOpen: (addOpen) => set({ addOpen }),
  live: {},
  setLive: (id, l) =>
    set((s) => {
      const live = { ...s.live };
      if (l) live[id] = l;
      else delete live[id];
      return { live };
    }),
  conn: "connecting",
  setConn: (conn) => set({ conn }),
}));
