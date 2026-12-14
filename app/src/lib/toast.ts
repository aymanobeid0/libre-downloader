import { create } from "zustand";

export interface Toast {
  id: number;
  ok: boolean;
  text: string;
}

interface ToastState {
  toasts: Toast[];
  show: (text: string, ok?: boolean) => void;
}

let next = 1;

/** Short pop-up messages that go away by themselves. */
export const useToast = create<ToastState>((set) => ({
  toasts: [],
  show: (text, ok = true) => {
    const id = next++;
    set((s) => ({ toasts: [...s.toasts, { id, ok, text }] }));
    // Errors stay a little longer so they can be read.
    setTimeout(() => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })), ok ? 2500 : 5000);
  },
}));

export const toast = (text: string, ok = true) => useToast.getState().show(text, ok);
