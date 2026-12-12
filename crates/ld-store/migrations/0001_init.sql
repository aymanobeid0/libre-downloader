CREATE TABLE downloads (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    url          TEXT    NOT NULL,
    file_name    TEXT,
    save_dir     TEXT    NOT NULL,
    status       TEXT    NOT NULL,
    priority     INTEGER NOT NULL DEFAULT 0,
    total_size   INTEGER,
    downloaded   INTEGER NOT NULL DEFAULT 0,
    connections  INTEGER NOT NULL DEFAULT 8,
    speed_limit  INTEGER,
    sha256       TEXT,
    error        TEXT,
    created_at   INTEGER NOT NULL,
    completed_at INTEGER
);

CREATE INDEX downloads_queue ON downloads (status, priority DESC, id);

-- Cookies, referer and user agent sent by the browser extension. Deleted when
-- the download completes, because cookies are sensitive.
CREATE TABLE request_headers (
    download_id INTEGER NOT NULL REFERENCES downloads (id) ON DELETE CASCADE,
    name        TEXT    NOT NULL,
    value       TEXT    NOT NULL
);

CREATE INDEX request_headers_download ON request_headers (download_id);
