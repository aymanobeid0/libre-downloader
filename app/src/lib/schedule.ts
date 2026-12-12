// Mirrors ld_protocol::Schedule::allows, for showing "starts at …" in the UI.
import type { Schedule } from "./types";

export function hhmm(s: string): number | null {
  const m = /^(\d{1,2}):(\d{2})$/.exec(s.trim());
  if (!m) return null;
  const h = Number(m[1]);
  const min = Number(m[2]);
  return h < 24 && min < 60 ? h * 60 + min : null;
}

export function scheduleAllows(s: Schedule, now = new Date()): boolean {
  if (!s.enabled) return true;
  const start = hhmm(s.start);
  if (start == null) return true;
  const stop = hhmm(s.stop);
  const len = stop != null && stop !== start ? (stop + 1440 - start) % 1440 : 1440;
  const day = (now.getDay() + 6) % 7; // 0 = Monday
  const minute = now.getHours() * 60 + now.getMinutes();
  const dayOk = (d: number) => s.days.length === 0 || s.days.includes(d);
  return (
    (dayOk(day) && minute >= start && minute - start < len) ||
    (dayOk((day + 6) % 7) && minute + 1440 - start < len)
  );
}
