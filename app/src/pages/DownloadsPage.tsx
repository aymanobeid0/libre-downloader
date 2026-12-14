import { useEffect } from "react";
import { useParams } from "react-router";
import { BulkPanel } from "../components/BulkPanel";
import { DetailsPanel } from "../components/DetailsPanel";
import { DownloadList } from "../components/DownloadList";
import { useDownloads } from "../lib/hooks";
import { useUi } from "../lib/store";
import { matchesFilter } from "./filters";

export function DownloadsPage() {
  const { filter = "all" } = useParams();
  const { data = [] } = useDownloads();
  const selectedId = useUi((s) => s.selectedId);
  const selection = useUi((s) => s.selection);
  // Newest first.
  const items = data.filter((d) => matchesFilter(d, filter)).sort((a, b) => b.id - a.id);
  const chosen = items.filter((d) => selection.includes(d.id));
  const selected = data.find((d) => d.id === selectedId);

  // Ctrl+A selects everything shown, Delete asks to delete the selection,
  // Escape clears it. Not while typing or while a pop-up is open.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement | null;
      if (el?.closest("input, textarea, select, [contenteditable=true], dialog")) return;
      const ui = useUi.getState();
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a") {
        e.preventDefault();
        ui.selectAll(items.map((d) => d.id));
      } else if (e.key === "Delete" && ui.selection.length > 0) {
        e.preventDefault();
        ui.askDelete(items.filter((d) => ui.selection.includes(d.id)).map((d) => d.id));
      } else if (e.key === "Escape") {
        ui.select(null);
      }
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [items]);

  return (
    <div className="downloads-page">
      <DownloadList items={items} />
      {chosen.length > 1 ? <BulkPanel items={chosen} /> : <DetailsPanel download={selected} />}
    </div>
  );
}
