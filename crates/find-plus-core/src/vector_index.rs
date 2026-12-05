//! Persistent local vectors for image and audio similarity.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::formats::{FormatFamily, FormatRegistry};
use crate::similar_audio::fingerprint as audio_fingerprint;
use crate::similar_images::fingerprint as image_fingerprint;

const VECTOR_INDEX_VERSION: u32 = 1;
const FINGERPRINT_MODEL: &str = "find-plus-local-fingerprint-v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VectorKind {
    Image,
    Audio,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VectorRecord {
    pub path: PathBuf,
    pub relative_path: PathBuf,
    pub kind: VectorKind,
    pub vector: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VectorSearchHit {
    pub path: PathBuf,
    pub relative_path: PathBuf,
    pub kind: VectorKind,
    pub score: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VectorIndexStats {
    pub images: u64,
    pub audio: u64,
    pub skipped: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VectorManifest {
    version: u32,
    model: String,
    records: Vec<VectorRecord>,
}

impl Default for VectorManifest {
    fn default() -> Self {
        Self {
            version: VECTOR_INDEX_VERSION,
            model: FINGERPRINT_MODEL.to_owned(),
            records: Vec::new(),
        }
    }
}

#[derive(Debug, Error)]
pub enum VectorIndexError {
    #[error("vector index I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("vector index JSON is invalid: {0}")]
    Json(#[from] serde_json::Error),
    #[error("vector index version is incompatible; rebuild the index")]
    Incompatible,
    #[error("workspace traversal failed: {0}")]
    Walk(String),
    #[error("vector index build was cancelled")]
    Cancelled,
}

pub struct PersistentVectorIndex {
    path: PathBuf,
    manifest: VectorManifest,
}

impl PersistentVectorIndex {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, VectorIndexError> {
        let path = path.as_ref().to_path_buf();
        if !path.is_file() {
            return Ok(Self {
                path,
                manifest: VectorManifest::default(),
            });
        }
        let manifest: VectorManifest = serde_json::from_slice(&std::fs::read(&path)?)?;
        if manifest.version != VECTOR_INDEX_VERSION || manifest.model != FINGERPRINT_MODEL {
            return Err(VectorIndexError::Incompatible);
        }
        Ok(Self { path, manifest })
    }

    pub fn rebuild(
        path: impl AsRef<Path>,
        root: &Path,
        cancelled: &AtomicBool,
    ) -> Result<(Self, VectorIndexStats), VectorIndexError> {
        let path = path.as_ref().to_path_buf();
        let mut manifest = VectorManifest::default();
        let mut stats = VectorIndexStats::default();
        let walker = WalkBuilder::new(root)
            .hidden(false)
            .parents(false)
            .ignore(true)
            .git_global(true)
            .git_ignore(true)
            .git_exclude(true)
            .follow_links(false)
            .build();
        for entry in walker {
            if cancelled.load(Ordering::Relaxed) {
                break;
            }
            let entry = entry.map_err(|error| VectorIndexError::Walk(error.to_string()))?;
            if !entry
                .file_type()
                .is_some_and(|file_type| file_type.is_file())
            {
                continue;
            }
            let Some(info) = FormatRegistry.classify(entry.path()) else {
                continue;
            };
            let vector = match info.family {
                FormatFamily::Image => image_fingerprint(entry.path())
                    .ok()
                    .map(|vector| (VectorKind::Image, vector)),
                FormatFamily::Audio => audio_fingerprint(entry.path())
                    .ok()
                    .map(|(vector, _)| (VectorKind::Audio, vector)),
                _ => None,
            };
            let Some((kind, vector)) = vector else {
                stats.skipped += 1;
                continue;
            };
            let relative_path = entry
                .path()
                .strip_prefix(root)
                .map_err(|error| VectorIndexError::Walk(error.to_string()))?
                .to_path_buf();
            manifest.records.push(VectorRecord {
                path: entry.path().to_path_buf(),
                relative_path,
                kind,
                vector,
            });
            match kind {
                VectorKind::Image => stats.images += 1,
                VectorKind::Audio => stats.audio += 1,
            }
        }
        if cancelled.load(Ordering::Relaxed) {
            return Err(VectorIndexError::Cancelled);
        }
        let index = Self { path, manifest };
        index.persist()?;
        Ok((index, stats))
    }

    pub fn search(&self, query: &[f32], kind: VectorKind, limit: usize) -> Vec<VectorSearchHit> {
        let mut hits = self
            .manifest
            .records
            .iter()
            .filter(|record| record.kind == kind)
            .map(|record| VectorSearchHit {
                path: record.path.clone(),
                relative_path: record.relative_path.clone(),
                kind: record.kind,
                score: cosine_similarity(query, &record.vector),
            })
            .collect::<Vec<_>>();
        hits.sort_by(|left, right| right.score.total_cmp(&left.score));
        hits.truncate(limit);
        hits
    }

    pub fn stats(&self) -> VectorIndexStats {
        let mut stats = VectorIndexStats::default();
        for record in &self.manifest.records {
            match record.kind {
                VectorKind::Image => stats.images += 1,
                VectorKind::Audio => stats.audio += 1,
            }
        }
        stats
    }

    fn persist(&self) -> Result<(), VectorIndexError> {
        let parent = self.path.parent().unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(parent)?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer(&mut temporary, &self.manifest)?;
        temporary.as_file().sync_all()?;
        temporary
            .persist(&self.path)
            .map_err(|error| VectorIndexError::Io(error.error))?;
        Ok(())
    }
}

fn cosine_similarity(left: &[f32], right: &[f32]) -> f32 {
    let dot = left.iter().zip(right).map(|(a, b)| a * b).sum::<f32>();
    let left_norm = left.iter().map(|value| value * value).sum::<f32>().sqrt();
    let right_norm = right.iter().map(|value| value * value).sum::<f32>().sqrt();
    (dot / (left_norm * right_norm).max(f32::EPSILON)).clamp(-1.0, 1.0)
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn vectors_survive_reopen_and_rank_similar_image_first() {
        let workspace = tempdir().expect("workspace");
        let queries = tempdir().expect("queries");
        let query_path = queries.path().join("query.png");
        let red_path = workspace.path().join("red.png");
        let blue_path = workspace.path().join("blue.png");
        image::RgbImage::from_pixel(24, 24, image::Rgb([220, 20, 20]))
            .save(&query_path)
            .expect("query image");
        image::RgbImage::from_pixel(24, 24, image::Rgb([190, 40, 40]))
            .save(&red_path)
            .expect("red image");
        image::RgbImage::from_pixel(24, 24, image::Rgb([20, 20, 220]))
            .save(&blue_path)
            .expect("blue image");
        let index_path = workspace.path().join("vectors.json");
        let (index, stats) =
            PersistentVectorIndex::rebuild(&index_path, workspace.path(), &AtomicBool::new(false))
                .expect("rebuild vectors");
        assert_eq!(stats.images, 2);
        drop(index);

        let reopened = PersistentVectorIndex::open(index_path).expect("open vectors");
        let query = image_fingerprint(&query_path).expect("query vector");
        let hits = reopened.search(&query, VectorKind::Image, 3);

        assert_eq!(hits[0].path, red_path);
        assert_eq!(hits.last().map(|hit| &hit.path), Some(&blue_path));
    }
}
