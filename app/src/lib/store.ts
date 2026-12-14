import { create } from "zustand";

export interface Live {
  speed: number;
  eta: number | null;
  connections: number;
}

export type ConnState = "connecting" | "online" | "offline";

interface UiState {
  /** The download shown in the details panel (the one last clicked). */
  selectedId: number | null;
  /** Every selected download (Ctrl/Shift click, Ctrl+A). */
  selection: number[];
  /** Select just this one (or nothing). */
  select: (id: number | null) => void;
  /** Ctrl+click: add or take out one download. */
  toggle: (id: number) => void;
  /** Shift+click: from the last clicked to `id`, in the order shown. */
  selectRange: (id: number, visible: number[]) => void;
  selectAll: (visible: number[]) => void;
  /** Ask before deleting these downloads (opens the confirmation pop-up). */
  deleting: number[] | null;
  askDelete: (ids: number[] | null) => void;
  addOpen: boolean;
  setAddOpen: (open: boolean) => void;
  /** Live numbers from progress events, per running download. */
  live: Record<number, Live>;
  setLive: (id: number, l: Live | null) => void;
  conn: ConnState;
  setConn: (c: ConnState) => void;
  /** Why the service could not be started, from the desktop shell. */
  connError: string | null;
  setConnError: (e: string | null) => void;
  /** Downloads that finished while we watched, for a short celebration. */
  justDone: Record<number, true>;
  markDone: (id: number) => void;
}

export const useUi = create<UiState>((set) => ({
  selectedId: null,
  selection: [],
  select: (id) => set({ selectedId: id, selection: id === null ? [] : [id] }),
  toggle: (id) =>
    set((s) => {
      const has = s.selection.includes(id);
      const selection = has ? s.selection.filter((x) => x !== id) : [...s.selection, id];
      return { selection, selectedId: has ? (selection.at(-1) ?? null) : id };
    }),
  selectRange: (id, visible) =>
    set((s) => {
      const from = visible.indexOf(s.selectedId ?? id);
      const to = visible.indexOf(id);
      if (from < 0 || to < 0) return { selectedId: id, selection: [id] };
      const [a, b] = from < to ? [from, to] : [to, from];
      // The anchor stays where it was, so Shift+click can be repeated.
      return {
        selection: visible.slice(a, b + 1),
        selectedId: s.selectedId ?? id,
      };
    }),
  selectAll: (visible) =>
    set((s) => ({
      selection: visible,
      selectedId: s.selectedId ?? visible[0] ?? null,
    })),
  deleting: null,
  askDelete: (deleting) => set({ deleting: deleting && deleting.length > 0 ? deleting : null }),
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
  connError: null,
  setConnError: (connError) => set({ connError }),
  justDone: {},
  markDone: (id) => {
    set((s) => ({ justDone: { ...s.justDone, [id]: true } }));
    setTimeout(
      () =>
        set((s) => {
          const justDone = { ...s.justDone };
          delete justDone[id];
          return { justDone };
        }),
      2500,
    );
  },
}));
