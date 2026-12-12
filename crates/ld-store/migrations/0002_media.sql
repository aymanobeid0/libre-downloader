-- Video/audio fetched with yt-dlp: the chosen quality.
ALTER TABLE downloads ADD COLUMN media_format TEXT;
