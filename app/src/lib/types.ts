// Mirrors crates/ld-protocol. Keep in sync when the API changes.

export type DownloadStatus = "queued" | "running" | "paused" | "completed" | "failed";

export interface Download {
  id: number;
  url: string;
  file_name: string | null;
  save_dir: string;
  status: DownloadStatus;
  priority: number;
  total_size: number | null;
  downloaded: number;
  connections: number;
  speed_limit: number | null;
  sha256: string | null;
  error: string | null;
  created_at: number;
  completed_at: number | null;
}

export interface AddDownload {
  url: string;
  save_dir?: string;
  file_name?: string;
  connections?: number;
  priority?: number;
  speed_limit?: number;
  sha256?: string;
  headers?: [string, string][];
  paused?: boolean;
}

export interface UpdateDownload {
  priority?: number;
  /** 0 removes the limit */
  speed_limit?: number;
  url?: string;
}

export interface Settings {
  port: number;
  download_dir: string;
  max_parallel: number;
  connections: number;
  /** bytes per second, 0 = unlimited */
  speed_limit: number;
}

export interface SegmentView {
  start: number;
  end: number;
  downloaded: number;
  active: boolean;
}

export type DaemonEvent =
  | { type: "added"; download: Download }
  | {
      type: "progress";
      id: number;
      downloaded: number;
      total: number | null;
      speed: number;
      eta: number | null;
      connections: number;
    }
  | { type: "updated"; download: Download }
  | { type: "removed"; id: number };
