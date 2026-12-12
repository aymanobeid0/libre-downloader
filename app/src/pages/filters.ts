import { categoryOf } from "../lib/categories";
import { displayName } from "../lib/format";
import type { Download } from "../lib/types";

export const STATE_FILTERS = ["all", "active", "queued", "paused", "completed", "failed"] as const;

export function matchesFilter(d: Download, filter: string): boolean {
  switch (filter) {
    case "all":
      return true;
    case "active":
      return d.status === "running";
    case "queued":
    case "paused":
    case "completed":
    case "failed":
      return d.status === filter;
    default:
      return categoryOf(displayName(d)) === filter;
  }
}
