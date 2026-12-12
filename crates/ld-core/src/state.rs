//! Download state persisted next to the `.part` file so an interrupted
//! download can resume exactly where it stopped.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const STATE_VERSION: u32 = 1;

/// A byte range `[start, end)` of the remote file. `pos` is the next byte
/// that still has to be written; everything in `[start, pos)` is on disk.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub start: u64,
    pub end: u64,
    pub pos: u64,
    /// Whether a worker is currently downloading this segment (runtime only).
    #[serde(skip)]
    pub owned: bool,
}

impl Segment {
    pub fn new(start: u64, end: u64) -> Self {
        Self {
            start,
            end,
            pos: start,
            owned: false,
        }
    }
    pub fn remaining(&self) -> u64 {
        self.end.saturating_sub(self.pos)
    }
    pub fn done(&self) -> bool {
        self.pos >= self.end
    }
    pub fn downloaded(&self) -> u64 {
        self.pos.min(self.end) - self.start
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DownloadState {
    pub version: u32,
    pub url: String,
    pub total_size: u64,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub segments: Vec<Segment>,
}

impl DownloadState {
    /// Split `total` bytes into `parts` roughly equal segments.
    pub fn split(total: u64, parts: usize) -> Vec<Segment> {
        let parts = (parts.max(1) as u64).min(total.max(1));
        let size = total / parts;
        (0..parts)
            .map(|i| {
                let start = i * size;
                let end = if i == parts - 1 { total } else { start + size };
                Segment::new(start, end)
            })
            .collect()
    }

    pub fn downloaded(&self) -> u64 {
        self.segments.iter().map(Segment::downloaded).sum()
    }

    pub fn is_complete(&self) -> bool {
        self.segments.iter().all(Segment::done)
    }

    /// Hand a segment to an idle connection.
    ///
    /// Prefers a segment nobody is working on. Otherwise steals the second
    /// half of the busiest segment, as long as both halves stay at least
    /// `min_split` bytes, so no connection sits idle near the end.
    pub fn claim(&mut self, min_split: u64) -> Option<usize> {
        if let Some(i) = self.segments.iter().position(|s| !s.owned && !s.done()) {
            self.segments[i].owned = true;
            return Some(i);
        }
        let (i, seg) = self
            .segments
            .iter()
            .enumerate()
            .filter(|(_, s)| s.owned)
            .max_by_key(|(_, s)| s.remaining())?;
        if seg.remaining() < min_split.max(1) * 2 {
            return None;
        }
        let mid = seg.pos + seg.remaining() / 2;
        let mut new = Segment::new(mid, seg.end);
        new.owned = true;
        self.segments[i].end = mid;
        self.segments.push(new);
        Some(self.segments.len() - 1)
    }

    pub fn release(&mut self, idx: usize) {
        if let Some(s) = self.segments.get_mut(idx) {
            s.owned = false;
        }
    }

    pub fn active(&self) -> usize {
        self.segments.iter().filter(|s| s.owned && !s.done()).count()
    }

    pub fn load(path: &Path) -> Result<Option<Self>> {
        if !path.exists() {
            return Ok(None);
        }
        let data = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        match serde_json::from_slice::<Self>(&data) {
            Ok(s) if s.version == STATE_VERSION => Ok(Some(s)),
            _ => Ok(None), // corrupt or old state: start over
        }
    }

    /// Atomic save: write a temp file then rename over the old one.
    pub fn save(&self, path: &Path) -> Result<()> {
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_covers_everything() {
        for (total, parts) in [(100, 8), (7, 8), (1, 4), (1_000_003, 16)] {
            let segs = DownloadState::split(total, parts);
            assert_eq!(segs[0].start, 0);
            assert_eq!(segs.last().unwrap().end, total);
            for w in segs.windows(2) {
                assert_eq!(w[0].end, w[1].start);
            }
        }
    }

    fn state(total: u64, parts: usize) -> DownloadState {
        DownloadState {
            version: STATE_VERSION,
            url: "http://x".into(),
            total_size: total,
            etag: None,
            last_modified: None,
            segments: DownloadState::split(total, parts),
        }
    }

    #[test]
    fn claim_prefers_free_segments_then_splits_the_largest() {
        let mut st = state(1000, 2);
        assert_eq!(st.claim(10), Some(0));
        assert_eq!(st.claim(10), Some(1));
        st.segments[0].pos = 400; // segment 0 has 100 left, segment 1 has 500
        assert_eq!(st.claim(10), Some(2));
        assert_eq!(st.segments[1].end, 750);
        assert_eq!((st.segments[2].start, st.segments[2].end), (750, 1000));
        // coverage is still exact
        let mut covered: Vec<_> = st.segments.iter().map(|s| (s.start, s.end)).collect();
        covered.sort();
        assert_eq!(covered, vec![(0, 500), (500, 750), (750, 1000)]);
    }

    #[test]
    fn claim_refuses_tiny_splits() {
        let mut st = state(100, 1);
        assert_eq!(st.claim(60), Some(0));
        assert_eq!(st.claim(60), None);
    }

    #[test]
    fn save_and_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.state.json");
        let mut st = state(1000, 4);
        st.segments[0].owned = true;
        st.segments[0].pos = 100;
        st.save(&p).unwrap();
        let back = DownloadState::load(&p).unwrap().unwrap();
        assert_eq!(back.downloaded(), 100);
        assert!(!back.segments[0].owned, "ownership is runtime-only");
    }
}
