//! Local perceptual image similarity used when no multimodal model is installed.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ignore::WalkBuilder;
use thiserror::Error;

use crate::formats::{FormatFamily, FormatRegistry};
use crate::model::{FileMatch, HitKind, Match, MatchLocation, Rect, SearchQuery, ViewerKind};
use crate::query::PathFilters;

#[derive(Debug, Error)]
pub enum SimilarImageError {
    #[error(transparent)]
    Query(#[from] crate::SearchError),
    #[error("query image could not be read: {0}")]
    QueryImage(String),
    #[error("workspace traversal failed: {0}")]
    Walk(String),
}

/// Visual similarity result before exact keyword filtering.
#[derive(Debug, Clone, PartialEq)]
pub struct SimilarImageHit {
    pub path: PathBuf,
    pub relative_path: PathBuf,
    pub score: f32,
}

/// Searches standalone image files with a local color/layout fingerprint.
///
/// This fallback is model-free and works fully offline. It is image-to-image
/// only; local multimodal text encoders can replace the fingerprint provider
/// without changing the result model.
pub fn search_similar_images(
    query: &SearchQuery,
    limit: usize,
    cancelled: &Arc<AtomicBool>,
) -> Result<Vec<FileMatch>, SimilarImageError> {
    let Some(crate::model::QueryMedia::Image(query_image)) = query.query_media() else {
        return Err(SimilarImageError::QueryImage(
            "SimilarImage requires an example image".to_owned(),
        ));
    };
    let query_vector = fingerprint(query_image)
        .map_err(|error| SimilarImageError::QueryImage(error.to_string()))?;
    let filters = PathFilters::compile(query.include(), query.exclude())?;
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
        if cancelled.load(Ordering::Relaxed) {
            break;
        }
        let entry = entry.map_err(|error| SimilarImageError::Walk(error.to_string()))?;
        if !entry
            .file_type()
            .is_some_and(|file_type| file_type.is_file())
        {
            continue;
        }
        let Some(info) = FormatRegistry.classify(entry.path()) else {
            continue;
        };
        if info.family != FormatFamily::Image || entry.path() == query_image {
            continue;
        }
        let relative_path = entry
            .path()
            .strip_prefix(query.root())
            .map_err(|error| SimilarImageError::Walk(error.to_string()))?
            .to_path_buf();
        if !filters.allows_path(&relative_path) {
            continue;
        }
        let Ok(candidate) = fingerprint(entry.path()) else {
            continue;
        };
        let score = cosine_similarity(&query_vector, &candidate);
        if score < 0.25 {
            continue;
        }
        hits.push(SimilarImageHit {
            path: entry.path().to_path_buf(),
            relative_path,
            score,
        });
    }

    hits.sort_by(|left, right| right.score.total_cmp(&left.score));
    hits.truncate(limit);
    Ok(hits
        .into_iter()
        .map(|hit| {
            let percent = (hit.score * 100.0).round();
            FileMatch::new(
                hit.path,
                hit.relative_path,
                ViewerKind::Image,
                vec![Match {
                    line_number: 1,
                    column_start: 1,
                    byte_start: 0,
                    byte_end: 0,
                    preview: format!("视觉相似度 {percent:.0}%"),
                    spans: Vec::new(),
                    location: MatchLocation::ImageRegion {
                        rect: Rect::default(),
                    },
                    kind: HitKind::Image,
                    score: hit.score,
                }],
            )
        })
        .collect())
}

pub(crate) fn fingerprint(path: &Path) -> image::ImageResult<Vec<f32>> {
    let image = image::ImageReader::open(path)?
        .with_guessed_format()?
        .decode()?
        .to_rgb8();
    let small = image::imageops::resize(&image, 8, 8, image::imageops::FilterType::Triangle);
    let mut vector = Vec::with_capacity(192 + 27);
    for pixel in small.pixels() {
        let [red, green, blue] = pixel.0;
        vector.extend([
            f32::from(red) / 255.0,
            f32::from(green) / 255.0,
            f32::from(blue) / 255.0,
        ]);
    }
    let tiny = image::imageops::resize(&image, 3, 3, image::imageops::FilterType::Triangle);
    for pixel in tiny.pixels() {
        let [red, green, blue] = pixel.0;
        vector.extend([
            f32::from(red) / 255.0,
            f32::from(green) / 255.0,
            f32::from(blue) / 255.0,
        ]);
    }
    let norm = vector
        .iter()
        .map(|value| value * value)
        .sum::<f32>()
        .sqrt()
        .max(f32::EPSILON);
    for value in &mut vector {
        *value /= norm;
    }
    Ok(vector)
}

fn cosine_similarity(left: &[f32], right: &[f32]) -> f32 {
    left.iter()
        .zip(right)
        .map(|(left, right)| left * right)
        .sum::<f32>()
        .clamp(-1.0, 1.0)
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;
    use crate::{SearchKind, SearchQuery};

    fn write_solid(path: &Path, color: [u8; 3]) {
        image::RgbImage::from_pixel(32, 32, image::Rgb(color))
            .save(path)
            .expect("write image");
    }

    #[test]
    fn similar_image_ranks_matching_color_before_unrelated_image() {
        let directory = tempdir().expect("workspace");
        let query_path = directory.path().join("query.png");
        let red_path = directory.path().join("red.png");
        let blue_path = directory.path().join("blue.png");
        write_solid(&query_path, [230, 20, 20]);
        write_solid(&red_path, [200, 30, 30]);
        write_solid(&blue_path, [20, 20, 230]);

        let query = SearchQuery::new(directory.path().to_path_buf(), "")
            .with_kind(SearchKind::SimilarImage)
            .with_query_media(Some(crate::model::QueryMedia::Image(query_path)));
        let results =
            search_similar_images(&query, 10, &Arc::new(AtomicBool::new(false))).expect("search");

        assert_eq!(results[0].path, red_path);
        assert!(results.iter().all(|result| result.path != blue_path));
    }

    #[test]
    fn similar_image_search_respects_include_and_exclude_rules() {
        // Arrange
        let directory = tempdir().expect("workspace");
        let keep = directory.path().join("keep");
        let skip = directory.path().join("skip");
        std::fs::create_dir_all(&keep).expect("keep folder");
        std::fs::create_dir_all(&skip).expect("skip folder");
        let query_path = directory.path().join("query.png");
        let matching_path = keep.join("matching.png");
        let excluded_path = keep.join("excluded.png");
        let skipped_path = skip.join("matching.png");
        write_solid(&query_path, [230, 20, 20]);
        write_solid(&matching_path, [200, 30, 30]);
        write_solid(&excluded_path, [190, 35, 35]);
        write_solid(&skipped_path, [180, 40, 40]);

        let query = SearchQuery::new(directory.path().to_path_buf(), "")
            .with_kind(SearchKind::SimilarImage)
            .with_query_media(Some(crate::model::QueryMedia::Image(query_path)))
            .with_include(Some("keep/**".into()))
            .with_exclude(Some("keep/excluded.png".into()));

        // Act
        let results =
            search_similar_images(&query, 10, &Arc::new(AtomicBool::new(false))).expect("search");

        // Assert
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].path, matching_path);
        assert!(results.iter().all(|result| result.path != excluded_path));
        assert!(results.iter().all(|result| result.path != skipped_path));
    }
}
