import type { SegmentView } from "../lib/types";

/** One bar for the whole file; each part drawn at its real position and size. */
export function SegmentBar({ segments, total }: { segments: SegmentView[]; total: number | null }) {
  const size = total ?? segments.at(-1)?.end ?? 0;
  if (!size || segments.length === 0) return <div className="segbar empty" />;
  return (
    <div className="segbar" role="img" aria-label={`${segments.length} parts`}>
      {segments.map((s) => {
        const width = ((s.end - s.start) / size) * 100;
        const fill = s.end > s.start ? (s.downloaded / (s.end - s.start)) * 100 : 100;
        return (
          <div
            key={s.start}
            className={`seg${s.active ? " active" : ""}`}
            style={{ insetInlineStart: `${(s.start / size) * 100}%`, width: `${width}%` }}
            title={`${Math.round(fill)}%`}
          >
            <div className="seg-fill" style={{ width: `${fill}%` }} />
          </div>
        );
      })}
    </div>
  );
}
