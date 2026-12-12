import { useParams } from "react-router";
import { DetailsPanel } from "../components/DetailsPanel";
import { DownloadList } from "../components/DownloadList";
import { useDownloads } from "../lib/hooks";
import { useUi } from "../lib/store";
import { matchesFilter } from "./filters";

export function DownloadsPage() {
  const { filter = "all" } = useParams();
  const { data = [] } = useDownloads();
  const selectedId = useUi((s) => s.selectedId);
  // Newest first.
  const items = data.filter((d) => matchesFilter(d, filter)).sort((a, b) => b.id - a.id);
  const selected = data.find((d) => d.id === selectedId);

  return (
    <div className="downloads-page">
      <DownloadList items={items} />
      <DetailsPanel download={selected} />
    </div>
  );
}
