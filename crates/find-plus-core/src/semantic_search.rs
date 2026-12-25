//! Text-to-image and text-to-video semantic search using local SigLIP embeddings.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ignore::WalkBuilder;
use thiserror::Error;

use crate::formats::{FormatFamily, FormatRegistry};
use crate::model::{
    FileMatch, HitKind, Match, MatchLocation, Rect, SearchKind, SearchQuery, ViewerKind,
};
use crate::process::hidden_command;
use crate::query::CompiledQuery;
use crate::semantic::{SemanticError, SemanticModels, cosine_similarity};

const IMAGE_THRESHOLD: f32 = 0.055;
const VIDEO_FRAME_INTERVAL_SECONDS: u64 = 2;
const MAX_VIDEO_FRAMES: usize = 90;

#[derive(Debug, Error)]
pub enum SemanticSearchError {
    #[error(transparent)]
    Semantic(#[from] SemanticError),
    #[error(transparent)]
    Query(#[from] crate::SearchError),
    #[error("workspace traversal failed: {0}")]
    Walk(String),
    #[error("video frame extraction failed: {0}")]
    Video(String),
}

/// Searches images and video frames for a text description such as `狗`.
pub fn search_semantic_visual(
    query: &SearchQuery,
    limit: usize,
    cancelled: &Arc<AtomicBool>,
) -> Result<Vec<FileMatch>, SemanticSearchError> {
    let compiled = CompiledQuery::compile(query.clone())?;
    let mut models = SemanticModels::from_environment()?;
    let text_embedding = models.embed_text(query.pattern())?;
    let mut hits = Vec::new();
    let walker = WalkBuilder::new(query.root())
        .hidden(false)
        .parents(false)
        .ignore(true)
        .git_global(true)
        .git_ignore(true)
        .git_exclude(true)
        .follow_links(false)
        .build();

    for entry in walker {
        if cancelled.load(Ordering::Relaxed) || hits.len() >= limit {
            break;
        }
        let entry = entry.map_err(|error| SemanticSearchError::Walk(error.to_string()))?;
        if !entry
            .file_type()
            .is_some_and(|file_type| file_type.is_file())
        {
            continue;
        }
        let path = entry.path();
        let Some(info) = FormatRegistry.classify(path) else {
            continue;
        };
        let relative_path = match path.strip_prefix(query.root()) {
            Ok(path) => path,
            Err(_) => continue,
        };
        if !compiled.allows_path(relative_path) {
            continue;
        }
        let include = match query.kind() {
            SearchKind::ImageDescription => info.family == FormatFamily::Image,
            SearchKind::VideoDescription => info.family == FormatFamily::Video,
            SearchKind::Hybrid => {
                matches!(info.family, FormatFamily::Image | FormatFamily::Video)
            }
            _ => false,
        };
        if !include {
            continue;
        }

        let result = match info.family {
            FormatFamily::Image => semantic_image_hit(
                path,
                relative_path,
                &text_embedding,
                &mut models,
                query.pattern(),
            )?,
            FormatFamily::Video => semantic_video_hit(
                path,
                relative_path,
                &text_embedding,
                &mut models,
                query.pattern(),
                cancelled,
            )?,
            _ => None,
        };
        if let Some(hit) = result {
            hits.push(hit);
        }
    }

    hits.sort_by(|left, right| right.matches[0].score.total_cmp(&left.matches[0].score));
    hits.truncate(limit);
    Ok(hits)
}

fn semantic_image_hit(
    path: &Path,
    relative_path: &Path,
    text_embedding: &[f32],
    models: &mut SemanticModels,
    query: &str,
) -> Result<Option<FileMatch>, SemanticSearchError> {
    let embedding = match models.embed_image(path) {
        Ok(embedding) => embedding,
        Err(_) => return Ok(None),
    };
    let score = cosine_similarity(text_embedding, &embedding);
    if score < IMAGE_THRESHOLD {
        return Ok(None);
    }
    let (width, height) = image::image_dimensions(path).unwrap_or((0, 0));
    Ok(Some(FileMatch::new(
        path.to_path_buf(),
        relative_path.to_path_buf(),
        ViewerKind::Image,
        vec![Match {
            line_number: 1,
            column_start: 1,
            byte_start: 0,
            byte_end: 0,
            preview: format!(
                "图像语义匹配“{query}” {:.0}%",
                score.clamp(0.0, 1.0) * 100.0
            ),
            spans: Vec::new(),
            location: MatchLocation::ImageRegion {
                rect: Rect::new(0.0, 0.0, width as f32, height as f32),
            },
            kind: HitKind::Image,
            score,
        }],
    )))
}

fn semantic_video_hit(
    path: &Path,
    relative_path: &Path,
    text_embedding: &[f32],
    models: &mut SemanticModels,
    query: &str,
    cancelled: &Arc<AtomicBool>,
) -> Result<Option<FileMatch>, SemanticSearchError> {
    let (_frame_directory, frames) = extract_video_frames(path, cancelled)?;
    let mut best: Option<(f32, u64, Vec<f32>)> = None;
    for (index, frame) in frames.iter().enumerate() {
        if cancelled.load(Ordering::Relaxed) {
            break;
        }
        let Ok(embedding) = models.embed_image(frame) else {
            continue;
        };
        let score = cosine_similarity(text_embedding, &embedding);
        let start_ms =
            u64::try_from(index).unwrap_or(u64::MAX) * VIDEO_FRAME_INTERVAL_SECONDS * 1_000;
        if best
            .as_ref()
            .is_none_or(|(best_score, _, _)| score > *best_score)
        {
            best = Some((score, start_ms, embedding));
        }
    }
    let Some((score, start_ms, _)) = best else {
        return Ok(None);
    };
    if score < IMAGE_THRESHOLD {
        return Ok(None);
    }
    Ok(Some(FileMatch::new(
        path.to_path_buf(),
        relative_path.to_path_buf(),
        ViewerKind::Video,
        vec![Match {
            line_number: 1,
            column_start: 1,
            byte_start: 0,
            byte_end: 0,
            preview: format!(
                "视频画面匹配“{query}” {:.0}%",
                score.clamp(0.0, 1.0) * 100.0
            ),
            spans: Vec::new(),
            location: MatchLocation::MediaRange {
                start_ms,
                end_ms: start_ms.saturating_add(VIDEO_FRAME_INTERVAL_SECONDS * 1_000),
            },
            kind: HitKind::Video,
            score,
        }],
    )))
}

fn extract_video_frames(
    path: &Path,
    cancelled: &Arc<AtomicBool>,
) -> Result<(tempfile::TempDir, Vec<PathBuf>), SemanticSearchError> {
    let directory =
        tempfile::tempdir().map_err(|error| SemanticSearchError::Video(error.to_string()))?;
    let pattern = directory.path().join("frame-%06d.jpg");
    let ffmpeg = std::env::var("FIND_PLUS_FFMPEG").unwrap_or_else(|_| "ffmpeg".to_owned());
    let output = hidden_command(ffmpeg)
        .arg("-v")
        .arg("error")
        .arg("-i")
        .arg(path)
        .arg("-vf")
        .arg(format!(
            "fps=1/{VIDEO_FRAME_INTERVAL_SECONDS},scale=224:224:force_original_aspect_ratio=decrease,pad=224:224:(ow-iw)/2:(oh-ih)/2"
        ))
        .arg("-frames:v")
        .arg(MAX_VIDEO_FRAMES.to_string())
        .arg(&pattern)
        .output()
        .map_err(|error| SemanticSearchError::Video(error.to_string()))?;
    if !output.status.success() {
        return Err(SemanticSearchError::Video(
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ));
    }
    if cancelled.load(Ordering::Relaxed) {
        return Ok((directory, Vec::new()));
    }
    let mut frames = std::fs::read_dir(directory.path())
        .map_err(|error| SemanticSearchError::Video(error.to_string()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "jpg"))
        .collect::<Vec<_>>();
    frames.sort();
    Ok((directory, frames))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chinese_dog_query_finds_dog_images_and_video_frames() {
        let Some(dog_image) = std::env::var_os("FIND_PLUS_DOG_IMAGE").map(PathBuf::from) else {
            return;
        };
        let workspace = tempfile::tempdir().expect("semantic workspace");
        let dog_path = workspace.path().join("dog.jpg");
        std::fs::copy(dog_image, &dog_path).expect("copy dog image");
        image::RgbImage::from_pixel(224, 224, image::Rgb([20, 40, 220]))
            .save(workspace.path().join("blue.png"))
            .expect("blue image");

        let ffmpeg = std::env::var("FIND_PLUS_FFMPEG").unwrap_or_else(|_| "ffmpeg".to_owned());
        let video_path = workspace.path().join("dog.mp4");
        let output = hidden_command(ffmpeg)
            .arg("-y")
            .arg("-loop")
            .arg("1")
            .arg("-i")
            .arg(&dog_path)
            .arg("-t")
            .arg("4")
            .arg("-r")
            .arg("5")
            .arg("-vf")
            .arg(
                "scale=640:480:force_original_aspect_ratio=decrease,\
                 pad=640:480:(ow-iw)/2:(oh-ih)/2",
            )
            .arg("-pix_fmt")
            .arg("yuv420p")
            .arg(&video_path)
            .output()
            .expect("create dog video");
        assert!(output.status.success());

        let cancelled = Arc::new(AtomicBool::new(false));
        let images = search_semantic_visual(
            &SearchQuery::new(workspace.path().to_path_buf(), "狗")
                .with_kind(SearchKind::ImageDescription),
            10,
            &cancelled,
        )
        .expect("image semantic search");
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].path, dog_path);

        let videos = search_semantic_visual(
            &SearchQuery::new(workspace.path().to_path_buf(), "狗")
                .with_kind(SearchKind::VideoDescription),
            10,
            &cancelled,
        )
        .expect("video semantic search");
        assert_eq!(videos.len(), 1);
        assert_eq!(videos[0].path, video_path);
        assert!(matches!(
            videos[0].matches[0].location,
            MatchLocation::MediaRange { .. }
        ));
    }
}
