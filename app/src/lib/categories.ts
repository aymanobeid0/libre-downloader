// Categories are derived from the file extension, client-side.

export type Category = "video" | "programs" | "documents" | "audio" | "archives" | "other";

const EXT: Record<Exclude<Category, "other">, string[]> = {
  video: ["mp4", "mkv", "avi", "mov", "webm", "wmv", "flv", "m4v", "ts"],
  programs: ["exe", "msi", "dmg", "pkg", "deb", "rpm", "appimage", "apk", "iso", "img"],
  documents: ["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "epub", "odt", "csv"],
  audio: ["mp3", "flac", "wav", "aac", "ogg", "m4a", "opus", "wma"],
  archives: ["zip", "rar", "7z", "tar", "gz", "xz", "bz2", "zst"],
};

export function categoryOf(name: string): Category {
  const ext = name.split(".").pop()?.toLowerCase() ?? "";
  for (const [cat, list] of Object.entries(EXT)) {
    if (list.includes(ext)) return cat as Category;
  }
  return "other";
}

export const CATEGORIES: Exclude<Category, "other">[] = ["video", "programs", "documents", "audio", "archives"];
