const UNITS = ["B", "KB", "MB", "GB", "TB"];

/** Keep "286 MB" in that order inside Arabic text (Unicode left-to-right isolate). */
const ltr = (s: string) => `\u2066${s}\u2069`;

function rawBytes(n: number): string {
  let i = 0;
  let v = n;
  while (v >= 1024 && i < UNITS.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toFixed(i === 0 || v >= 100 ? 0 : 1)} ${UNITS[i]}`;
}

export function bytes(n: number | null | undefined): string {
  return n == null ? "—" : ltr(rawBytes(n));
}

export function speed(bps: number | null | undefined): string {
  return bps ? ltr(`${rawBytes(bps)}/s`) : "—";
}

export function eta(seconds: number | null | undefined): string {
  if (seconds == null || !isFinite(seconds)) return "—";
  const s = Math.round(seconds);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  const pad = (x: number) => String(x).padStart(2, "0");
  return ltr(h > 0 ? `${h}:${pad(m)}:${pad(sec)}` : `${m}:${pad(sec)}`);
}

export function percent(done: number, total: number | null): number {
  return total && total > 0 ? Math.min(100, (done / total) * 100) : 0;
}

export function displayName(d: { file_name: string | null; url: string }): string {
  if (d.file_name) return d.file_name;
  try {
    const last = new URL(d.url).pathname.split("/").filter(Boolean).pop();
    return last ? decodeURIComponent(last) : d.url;
  } catch {
    return d.url;
  }
}

export function pctText(p: number, digits = 0): string {
  return ltr(`${p.toFixed(digits)}%`);
}
