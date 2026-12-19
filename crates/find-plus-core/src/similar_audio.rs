//! Local audio-envelope and zero-crossing similarity search.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ignore::WalkBuilder;
use symphonia::core::audio::sample::Sample;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use thiserror::Error;

use crate::formats::{FormatFamily, FormatRegistry};
use crate::model::{FileMatch, HitKind, Match, MatchLocation, QueryMedia, SearchQuery, ViewerKind};
use crate::query::PathFilters;

#[derive(Debug, Error)]
pub enum SimilarAudioError {
    #[error(transparent)]
    Query(#[from] crate::SearchError),
    #[error("query audio could not be decoded: {0}")]
    QueryAudio(String),
    #[error("workspace traversal failed: {0}")]
    Walk(String),
}

/// Audio similarity result before conversion to the UI search model.
#[derive(Debug, Clone, PartialEq)]
pub struct SimilarAudioHit {
    pub path: PathBuf,
    pub relative_path: PathBuf,
    pub score: f32,
    pub analyzed_ms: u64,
}

/// Searches audio and video audio tracks by local temporal fingerprints.
pub fn search_similar_audio(
    query: &SearchQuery,
    limit: usize,
    cancelled: &Arc<AtomicBool>,
) -> Result<Vec<FileMatch>, SimilarAudioError> {
    let query_audio = match query.query_media() {
        Some(QueryMedia::Audio(path) | QueryMedia::Video(path)) => path,
        _ => {
            return Err(SimilarAudioError::QueryAudio(
                "SimilarAudio requires an example audio or video file".to_owned(),
            ));
        }
    };
    let (query_fingerprint, _) = fingerprint(query_audio).map_err(SimilarAudioError::QueryAudio)?;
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
        let entry = entry.map_err(|error| SimilarAudioError::Walk(error.to_string()))?;
        if !entry
            .file_type()
            .is_some_and(|file_type| file_type.is_file())
        {
            continue;
        }
        let Some(info) = FormatRegistry.classify(entry.path()) else {
            continue;
        };
        if !matches!(info.family, FormatFamily::Audio | FormatFamily::Video)
            || entry.path() == query_audio
        {
            continue;
        }
        let relative_path = entry
            .path()
            .strip_prefix(query.root())
            .map_err(|error| SimilarAudioError::Walk(error.to_string()))?
            .to_path_buf();
        if !filters.allows_path(&relative_path) {
            continue;
        }
        let Ok((candidate, analyzed_ms)) = fingerprint(entry.path()) else {
            continue;
        };
        let score = cosine_similarity(&query_fingerprint, &candidate);
        if score < 0.90 {
            continue;
        }
        hits.push(SimilarAudioHit {
            path: entry.path().to_path_buf(),
            relative_path,
            score,
            analyzed_ms,
        });
    }

    hits.sort_by(|left, right| right.score.total_cmp(&left.score));
    hits.truncate(limit);
    Ok(hits
        .into_iter()
        .map(|hit| {
            let percent = (hit.score * 100.0).round();
            let viewer = FormatRegistry
                .classify(&hit.path)
                .map_or(ViewerKind::Audio, |info| info.viewer);
            FileMatch::new(
                hit.path,
                hit.relative_path,
                viewer,
                vec![Match {
                    line_number: 1,
                    column_start: 1,
                    byte_start: 0,
                    byte_end: 0,
                    preview: format!("音频相似度 {percent:.0}%"),
                    spans: Vec::new(),
                    location: MatchLocation::MediaRange {
                        start_ms: 0,
                        end_ms: hit.analyzed_ms,
                    },
                    kind: HitKind::Audio,
                    score: hit.score,
                }],
            )
        })
        .collect())
}

pub(crate) fn fingerprint(path: &Path) -> Result<(Vec<f32>, u64), String> {
    let source = Box::new(std::fs::File::open(path).map_err(|error| error.to_string())?);
    let stream = MediaSourceStream::new(source, Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|extension| extension.to_str()) {
        hint.with_extension(extension);
    }
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|error| error.to_string())?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| "media has no audio track".to_owned())?;
    let codec_parameters = track
        .codec_params
        .as_ref()
        .and_then(|parameters| parameters.audio())
        .ok_or_else(|| "audio codec parameters are missing".to_owned())?;
    let sample_rate = codec_parameters.sample_rate.unwrap_or(48_000).max(1);
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(codec_parameters, &AudioDecoderOptions::default())
        .map_err(|error| error.to_string())?;
    let track_id = track.id;
    let max_samples = u64::from(sample_rate) * 30;
    let mut mono_samples = Vec::<f32>::with_capacity(max_samples as usize);

    while (mono_samples.len() as u64) < max_samples {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(SymphoniaError::ResetRequired) => break,
            Err(error) => return Err(error.to_string()),
        };
        if packet.track_id != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            Err(SymphoniaError::DecodeError(_) | SymphoniaError::IoError(_)) => continue,
            Err(error) => return Err(error.to_string()),
        };
        let channels = decoded.spec().channels().count();
        let frame_count = decoded.frames();
        let mut interleaved = vec![f32::MID; frame_count.saturating_mul(channels)];
        decoded.copy_to_slice_interleaved(&mut interleaved);
        for frame in interleaved.chunks(channels.max(1)) {
            mono_samples.push(frame.iter().copied().sum::<f32>() / channels.max(1) as f32);
            if mono_samples.len() as u64 >= max_samples {
                break;
            }
        }
    }

    if mono_samples.is_empty() {
        return Err("audio track produced no samples".to_owned());
    }
    let block_count = 64.min(mono_samples.len()).max(1);
    let block_size = mono_samples.len().div_ceil(block_count);
    let mut energy = Vec::with_capacity(block_count);
    let mut zero_crossings = Vec::with_capacity(block_count);
    for block in mono_samples.chunks(block_size) {
        let rms = (block.iter().map(|sample| sample * sample).sum::<f32>()
            / block.len().max(1) as f32)
            .sqrt();
        let crossings = block
            .windows(2)
            .filter(|pair| (pair[0] >= 0.0) != (pair[1] >= 0.0))
            .count() as f32
            / block.len().max(1) as f32;
        energy.push(rms);
        zero_crossings.push(crossings);
    }
    normalize(&mut energy);
    let mean_zero_crossing =
        zero_crossings.iter().sum::<f32>() / zero_crossings.len().max(1) as f32;
    let mut fingerprint = Vec::with_capacity(block_count * 2 + 1);
    fingerprint.extend(energy);
    fingerprint.extend(zero_crossings);
    fingerprint.push(mean_zero_crossing);
    let analyzed_ms =
        u64::try_from(mono_samples.len()).unwrap_or(u64::MAX) * 1_000 / u64::from(sample_rate);
    Ok((fingerprint, analyzed_ms))
}

fn normalize(values: &mut [f32]) {
    let norm = values
        .iter()
        .map(|value| value * value)
        .sum::<f32>()
        .sqrt()
        .max(f32::EPSILON);
    for value in values {
        *value /= norm;
    }
}

fn cosine_similarity(left: &[f32], right: &[f32]) -> f32 {
    let dot = left
        .iter()
        .zip(right)
        .map(|(left, right)| left * right)
        .sum::<f32>();
    let left_norm = left.iter().map(|value| value * value).sum::<f32>().sqrt();
    let right_norm = right.iter().map(|value| value * value).sum::<f32>().sqrt();
    (dot / (left_norm * right_norm).max(f32::EPSILON)).clamp(-1.0, 1.0)
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;
    use std::io::Write;

    use tempfile::tempdir;

    use super::*;
    use crate::{SearchKind, SearchQuery};

    fn write_wav(path: &Path, frequency: f32) {
        let sample_rate = 8_000_u32;
        let seconds = 2_u32;
        let sample_count = sample_rate * seconds;
        let data_size = sample_count * 2;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_size).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16_u32.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2_u16.to_le_bytes());
        bytes.extend_from_slice(&16_u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_size.to_le_bytes());
        for index in 0..sample_count {
            let time = index as f32 / sample_rate as f32;
            let sample = ((time * frequency * TAU).sin() * 16_000.0) as i16;
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        let mut file = std::fs::File::create(path).expect("create WAV");
        file.write_all(&bytes).expect("write WAV");
    }

    #[test]
    fn similar_audio_distinguishes_temporal_frequency_content() {
        let directory = tempdir().expect("workspace");
        let query_path = directory.path().join("query.wav");
        let matching_path = directory.path().join("matching.wav");
        let different_path = directory.path().join("different.wav");
        write_wav(&query_path, 440.0);
        write_wav(&matching_path, 440.0);
        write_wav(&different_path, 110.0);

        let query = SearchQuery::new(directory.path().to_path_buf(), "")
            .with_kind(SearchKind::SimilarAudio)
            .with_query_media(Some(QueryMedia::Audio(query_path)));
        let results =
            search_similar_audio(&query, 10, &Arc::new(AtomicBool::new(false))).expect("search");

        assert_eq!(results[0].path, matching_path);
        assert!(results.iter().all(|result| result.path != different_path));
    }

    #[test]
    fn similar_audio_search_respects_include_and_exclude_rules() {
        // Arrange
        let directory = tempdir().expect("workspace");
        let keep = directory.path().join("keep");
        let skip = directory.path().join("skip");
        std::fs::create_dir_all(&keep).expect("keep folder");
        std::fs::create_dir_all(&skip).expect("skip folder");
        let query_path = directory.path().join("query.wav");
        let matching_path = keep.join("matching.wav");
        let excluded_path = keep.join("excluded.wav");
        let skipped_path = skip.join("matching.wav");
        write_wav(&query_path, 440.0);
        write_wav(&matching_path, 440.0);
        write_wav(&excluded_path, 440.0);
        write_wav(&skipped_path, 440.0);

        let query = SearchQuery::new(directory.path().to_path_buf(), "")
            .with_kind(SearchKind::SimilarAudio)
            .with_query_media(Some(QueryMedia::Audio(query_path)))
            .with_include(Some("keep/**".into()))
            .with_exclude(Some("keep/excluded.wav".into()));

        // Act
        let results =
            search_similar_audio(&query, 10, &Arc::new(AtomicBool::new(false))).expect("search");

        // Assert
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].path, matching_path);
        assert!(results.iter().all(|result| result.path != excluded_path));
        assert!(results.iter().all(|result| result.path != skipped_path));
    }
}
