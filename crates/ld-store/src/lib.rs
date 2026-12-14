//! `ld-store`: the download list in SQLite (`library.db`).
//!
//! Per-segment progress lives next to each file in its `.state.json` (see
//! `ld-core`); this database keeps the list, the queue order and totals.

use std::path::Path;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use ld_protocol::{Download, DownloadId, DownloadStatus, UpdateDownload};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteRow, SqliteSynchronous};
use sqlx::{Row, SqlitePool};

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// What to insert; defaults already resolved by the daemon.
#[derive(Clone, Debug, Default)]
pub struct NewDownload {
    pub url: String,
    pub file_name: Option<String>,
    pub save_dir: String,
    pub status: Option<DownloadStatus>,
    pub priority: i64,
    pub connections: u32,
    pub speed_limit: Option<u64>,
    pub sha256: Option<String>,
    pub headers: Vec<(String, String)>,
    pub media_format: Option<String>,
    /// Known size up front (e.g. a video's estimate).
    pub total_size: Option<u64>,
}

#[derive(Clone)]
pub struct Store {
    pool: SqlitePool,
}

/// Column list, as a macro so queries stay `&'static str` (sqlx refuses
/// strings built at runtime, to rule out SQL injection).
macro_rules! columns {
    () => {
        "id, url, file_name, save_dir, status, priority, total_size, downloaded, \
         connections, speed_limit, sha256, error, created_at, completed_at, media_format"
    };
}

/// The migration checksums cover the SQL text byte for byte, so the same file
/// checked out with CRLF (Windows) or LF (elsewhere) line endings looks
/// "modified" to an existing database. When an applied migration differs from
/// ours only by its line endings, record our checksum instead.
async fn repair_line_endings(pool: &SqlitePool, migrator: &sqlx::migrate::Migrator) -> Result<()> {
    use sha2::{Digest, Sha384};
    let table: Option<String> =
        sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations'")
            .fetch_optional(pool)
            .await?;
    if table.is_none() {
        return Ok(());
    }
    let applied: Vec<(i64, Vec<u8>)> = sqlx::query_as("SELECT version, checksum FROM _sqlx_migrations")
        .fetch_all(pool)
        .await?;
    for m in migrator.iter() {
        let Some((_, stored)) = applied.iter().find(|(v, _)| *v == m.version) else {
            continue;
        };
        if stored.as_slice() == &*m.checksum {
            continue;
        }
        let lf = m.sql.as_str().replace("\r\n", "\n");
        let crlf = lf.replace('\n', "\r\n");
        let same_text = [lf, crlf]
            .iter()
            .any(|text| Sha384::digest(text.as_bytes()).as_slice() == stored.as_slice());
        if same_text {
            sqlx::query("UPDATE _sqlx_migrations SET checksum = ? WHERE version = ?")
                .bind(&*m.checksum)
                .bind(m.version)
                .execute(pool)
                .await?;
        }
    }
    Ok(())
}

impl Store {
    /// Open (or create) the database and apply migrations.
    pub async fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let opts = SqliteConnectOptions::from_str(&format!("sqlite://{}", path.display()))?
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(opts)
            .await
            .with_context(|| format!("opening {}", path.display()))?;
        let migrator = sqlx::migrate!("./migrations");
        repair_line_endings(&pool, &migrator)
            .await
            .context("checking applied migrations")?;
        migrator.run(&pool).await.context("migrating the database")?;
        Ok(Self { pool })
    }

    pub async fn insert(&self, d: NewDownload) -> Result<Download> {
        let mut tx = self.pool.begin().await?;
        let id: i64 = sqlx::query(
            "INSERT INTO downloads (url, file_name, save_dir, status, priority, connections, speed_limit, sha256, created_at, media_format, total_size)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(&d.url)
        .bind(&d.file_name)
        .bind(&d.save_dir)
        .bind(d.status.unwrap_or(DownloadStatus::Queued).as_str())
        .bind(d.priority)
        .bind(d.connections as i64)
        .bind(d.speed_limit.map(|v| v as i64))
        .bind(&d.sha256)
        .bind(now())
        .bind(&d.media_format)
        .bind(d.total_size.map(|v| v as i64))
        .fetch_one(&mut *tx)
        .await?
        .try_get(0)?;
        for (name, value) in &d.headers {
            sqlx::query("INSERT INTO request_headers (download_id, name, value) VALUES (?, ?, ?)")
                .bind(id)
                .bind(name)
                .bind(value)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        self.get(id).await?.context("inserted row vanished")
    }

    pub async fn get(&self, id: DownloadId) -> Result<Option<Download>> {
        let row = sqlx::query(concat!("SELECT ", columns!(), " FROM downloads WHERE id = ?"))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        row.map(|r| from_row(&r)).transpose()
    }

    /// All downloads, oldest first.
    pub async fn list(&self) -> Result<Vec<Download>> {
        let rows = sqlx::query(concat!("SELECT ", columns!(), " FROM downloads ORDER BY id"))
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(from_row).collect()
    }

    /// Queued downloads in the order they should start: priority, then age.
    pub async fn next_queued(&self, limit: u32) -> Result<Vec<Download>> {
        let rows = sqlx::query(concat!(
            "SELECT ",
            columns!(),
            " FROM downloads WHERE status = 'queued' ORDER BY priority DESC, id LIMIT ?"
        ))
        .bind(limit as i64)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(from_row).collect()
    }

    pub async fn headers(&self, id: DownloadId) -> Result<Vec<(String, String)>> {
        let rows = sqlx::query("SELECT name, value FROM request_headers WHERE download_id = ? ORDER BY rowid")
            .bind(id)
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(|r| Ok((r.try_get(0)?, r.try_get(1)?))).collect()
    }

    pub async fn set_status(&self, id: DownloadId, status: DownloadStatus, error: Option<&str>) -> Result<()> {
        let completed_at = (status == DownloadStatus::Completed).then(now);
        sqlx::query(
            "UPDATE downloads SET status = ?, error = ?, completed_at = COALESCE(?, completed_at) WHERE id = ?",
        )
        .bind(status.as_str())
        .bind(error)
        .bind(completed_at)
        .bind(id)
        .execute(&self.pool)
        .await?;
        if status == DownloadStatus::Completed {
            sqlx::query("DELETE FROM request_headers WHERE download_id = ?")
                .bind(id)
                .execute(&self.pool)
                .await?;
        }
        Ok(())
    }

    pub async fn set_progress(&self, id: DownloadId, downloaded: u64, total: Option<u64>) -> Result<()> {
        sqlx::query("UPDATE downloads SET downloaded = ?, total_size = COALESCE(?, total_size) WHERE id = ?")
            .bind(downloaded as i64)
            .bind(total.map(|t| t as i64))
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn set_file_name(&self, id: DownloadId, name: &str) -> Result<()> {
        sqlx::query("UPDATE downloads SET file_name = ? WHERE id = ?")
            .bind(name)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn update(&self, id: DownloadId, u: &UpdateDownload) -> Result<Option<Download>> {
        if let Some(p) = u.priority {
            sqlx::query("UPDATE downloads SET priority = ? WHERE id = ?")
                .bind(p)
                .bind(id)
                .execute(&self.pool)
                .await?;
        }
        if let Some(limit) = u.speed_limit {
            let limit = (limit > 0).then_some(limit as i64);
            sqlx::query("UPDATE downloads SET speed_limit = ? WHERE id = ?")
                .bind(limit)
                .bind(id)
                .execute(&self.pool)
                .await?;
        }
        if let Some(url) = &u.url {
            sqlx::query("UPDATE downloads SET url = ? WHERE id = ?")
                .bind(url)
                .bind(id)
                .execute(&self.pool)
                .await?;
        }
        self.get(id).await
    }

    pub async fn delete(&self, id: DownloadId) -> Result<bool> {
        let r = sqlx::query("DELETE FROM downloads WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected() > 0)
    }

    /// After a crash or reboot, downloads that were running go back to the
    /// queue so they resume. Returns how many.
    pub async fn requeue_interrupted(&self) -> Result<u64> {
        let r = sqlx::query("UPDATE downloads SET status = 'queued' WHERE status = 'running'")
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected())
    }

    pub async fn close(&self) {
        self.pool.close().await;
    }
}

fn from_row(r: &SqliteRow) -> Result<Download> {
    let status: String = r.try_get("status")?;
    Ok(Download {
        id: r.try_get("id")?,
        url: r.try_get("url")?,
        file_name: r.try_get("file_name")?,
        save_dir: r.try_get("save_dir")?,
        status: DownloadStatus::parse(&status).with_context(|| format!("unknown status {status:?}"))?,
        priority: r.try_get("priority")?,
        total_size: r.try_get::<Option<i64>, _>("total_size")?.map(|v| v as u64),
        downloaded: r.try_get::<i64, _>("downloaded")? as u64,
        connections: r.try_get::<i64, _>("connections")? as u32,
        speed_limit: r.try_get::<Option<i64>, _>("speed_limit")?.map(|v| v as u64),
        sha256: r.try_get("sha256")?,
        error: r.try_get("error")?,
        created_at: r.try_get("created_at")?,
        completed_at: r.try_get("completed_at")?,
        media_format: r.try_get("media_format")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(&dir.path().join("library.db")).await.unwrap();
        (dir, s)
    }

    #[tokio::test]
    async fn reopens_a_database_migrated_with_other_line_endings() {
        use sha2::{Digest, Sha384};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.db");
        let s = Store::open(&path).await.unwrap();
        // Pretend migration 1 was applied from a CRLF checkout.
        let migrator = sqlx::migrate!("./migrations");
        let first = migrator.iter().next().unwrap();
        let crlf = first.sql.as_str().replace("\r\n", "\n").replace('\n', "\r\n");
        sqlx::query("UPDATE _sqlx_migrations SET checksum = ? WHERE version = ?")
            .bind(Sha384::digest(crlf.as_bytes()).to_vec())
            .bind(first.version)
            .execute(&s.pool)
            .await
            .unwrap();
        s.pool.close().await;
        let s = Store::open(&path).await.unwrap();
        s.pool.close().await;

        // A real change is still refused.
        let p = SqlitePool::connect(&format!("sqlite://{}", path.display()))
            .await
            .unwrap();
        sqlx::query("UPDATE _sqlx_migrations SET checksum = x'00' WHERE version = 1")
            .execute(&p)
            .await
            .unwrap();
        p.close().await;
        assert!(Store::open(&path).await.is_err());
    }

    fn new(url: &str, priority: i64) -> NewDownload {
        NewDownload {
            url: url.into(),
            save_dir: "/tmp".into(),
            priority,
            connections: 8,
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn insert_get_list_delete() {
        let (_d, s) = store().await;
        let a = s
            .insert(NewDownload {
                headers: vec![("Cookie".into(), "a=b".into())],
                ..new("http://a", 0)
            })
            .await
            .unwrap();
        assert_eq!(a.status, DownloadStatus::Queued);
        assert_eq!(
            s.headers(a.id).await.unwrap(),
            vec![("Cookie".to_string(), "a=b".to_string())]
        );
        s.insert(new("http://b", 0)).await.unwrap();
        assert_eq!(s.list().await.unwrap().len(), 2);
        assert!(s.delete(a.id).await.unwrap());
        assert!(s.get(a.id).await.unwrap().is_none());
        assert!(s.headers(a.id).await.unwrap().is_empty(), "headers cascade");
    }

    #[tokio::test]
    async fn queue_order_is_priority_then_age() {
        let (_d, s) = store().await;
        let low = s.insert(new("http://low", 0)).await.unwrap();
        let high = s.insert(new("http://high", 5)).await.unwrap();
        let low2 = s.insert(new("http://low2", 0)).await.unwrap();
        let paused = s
            .insert(NewDownload {
                status: Some(DownloadStatus::Paused),
                ..new("http://p", 9)
            })
            .await
            .unwrap();
        let ids: Vec<_> = s.next_queued(10).await.unwrap().iter().map(|d| d.id).collect();
        assert_eq!(ids, vec![high.id, low.id, low2.id]);
        assert!(!ids.contains(&paused.id));
    }

    #[tokio::test]
    async fn status_progress_and_recovery() {
        let (_d, s) = store().await;
        let d = s
            .insert(NewDownload {
                headers: vec![("Cookie".into(), "x".into())],
                ..new("http://a", 0)
            })
            .await
            .unwrap();
        s.set_status(d.id, DownloadStatus::Running, None).await.unwrap();
        s.set_progress(d.id, 50, Some(100)).await.unwrap();
        assert_eq!(s.requeue_interrupted().await.unwrap(), 1);
        let d2 = s.get(d.id).await.unwrap().unwrap();
        assert_eq!(
            (d2.status, d2.downloaded, d2.total_size),
            (DownloadStatus::Queued, 50, Some(100))
        );

        s.set_status(d.id, DownloadStatus::Completed, None).await.unwrap();
        let done = s.get(d.id).await.unwrap().unwrap();
        assert!(done.completed_at.is_some());
        assert!(s.headers(d.id).await.unwrap().is_empty(), "cookies removed when done");
    }

    #[tokio::test]
    async fn update_fields() {
        let (_d, s) = store().await;
        let d = s.insert(new("http://a", 0)).await.unwrap();
        let u = UpdateDownload {
            priority: Some(3),
            speed_limit: Some(1000),
            url: Some("http://new".into()),
        };
        let d = s.update(d.id, &u).await.unwrap().unwrap();
        assert_eq!(
            (d.priority, d.speed_limit, d.url.as_str()),
            (3, Some(1000), "http://new")
        );
        let d = s
            .update(
                d.id,
                &UpdateDownload {
                    speed_limit: Some(0),
                    ..Default::default()
                },
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(d.speed_limit, None);
    }

    #[tokio::test]
    async fn reopening_keeps_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.db");
        let s = Store::open(&path).await.unwrap();
        s.insert(new("http://a", 0)).await.unwrap();
        s.close().await;
        let s = Store::open(&path).await.unwrap();
        assert_eq!(s.list().await.unwrap().len(), 1);
    }
}
