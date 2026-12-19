use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use lofty::prelude::{Accessor, TaggedFileExt};
use regex::Regex;

use crate::config::SpeechLanguage;
use crate::formats::{FormatFamily, FormatRegistry};
use crate::model::{
    DocumentId, DocumentPage, ExtractedDocument, HitKind, MediaSegment, PageSource, ViewerKind,
};
use crate::runtime_paths::configured_executable;

use super::{ScanError, Scanner, ocr};

/// Searches media metadata, sidecar transcripts, and subtitle timestamps.
///
/// ASR and audio-event models can feed the same sidecar contract without
/// coupling model APIs to the search core.
#[derive(Debug, Clone)]
pub struct MediaScanner {
    tesseract_executable: Option<String>,
    tesseract_languages: Option<String>,
    frame_ocr_enabled: bool,
    transcription_enabled: bool,
    speech_language: SpeechLanguage,
}

impl Default for MediaScanner {
    fn default() -> Self {
        Self::new(None, None)
    }
}

impl MediaScanner {
    pub fn new(tesseract_executable: Option<String>, tesseract_languages: Option<String>) -> Self {
        Self {
            tesseract_executable,
            tesseract_languages,
            frame_ocr_enabled: true,
            transcription_enabled: false,
            speech_language: SpeechLanguage::Auto,
        }
    }

    pub fn with_frame_ocr(mut self, enabled: bool) -> Self {
        self.frame_ocr_enabled = enabled;
        self
    }

    pub fn with_transcription(mut self, enabled: bool) -> Self {
        self.transcription_enabled = enabled;
        self
    }

    /// Selects the spoken language passed to the local speech recognizer.
    pub fn with_speech_language(mut self, language: SpeechLanguage) -> Self {
        self.speech_language = language;
        self
    }
}

impl Scanner for MediaScanner {
    fn name(&self) -> &'static str {
        "media"
    }

    fn supports(&self, info: crate::formats::FormatInfo) -> bool {
        matches!(
            info.family,
            FormatFamily::Audio | FormatFamily::Video | FormatFamily::Subtitle
        )
    }

    fn extract(
        &self,
        path: &Path,
        relative_path: &Path,
        max_file_bytes: u64,
        cancelled: &Arc<AtomicBool>,
    ) -> Result<Option<ExtractedDocument>, ScanError> {
        if cancelled.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let info = FormatRegistry
            .classify(path)
            .ok_or_else(|| ScanError::unsupported(path))?;

        if info.family == FormatFamily::Subtitle {
            let metadata = std::fs::metadata(path).map_err(|error| ScanError::io(path, error))?;
            if metadata.len() > max_file_bytes {
                return Err(ScanError::too_large(path));
            }
            let content =
                std::fs::read_to_string(path).map_err(|error| ScanError::io(path, error))?;
            let segments = subtitle_segments(&content);
            return Ok(Some(ExtractedDocument {
                document_id: DocumentId::from_relative_path(relative_path),
                path: path.to_path_buf(),
                relative_path: relative_path.to_path_buf(),
                viewer: ViewerKind::Text,
                pages: vec![DocumentPage {
                    page_number: 1,
                    width: 0.0,
                    height: 0.0,
                    text: content,
                    source: PageSource::TextLayer,
                    table: None,
                }],
                media_segments: segments,
            }));
        }

        let mut segments = vec![MediaSegment {
            start_ms: 0,
            end_ms: 0,
            text: media_label_and_tags(path),
            kind: media_hit_kind(info.family),
            score: 1.0,
        }];

        for sidecar_path in sidecar_paths(path) {
            if cancelled.load(Ordering::Relaxed) {
                return Ok(None);
            }
            let content = std::fs::read_to_string(&sidecar_path)
                .map_err(|error| ScanError::io(&sidecar_path, error))?;
            let extension = sidecar_path
                .extension()
                .and_then(|extension| extension.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            match extension.as_str() {
                "srt" | "vtt" | "ass" | "ssa" => segments.extend(subtitle_segments(&content)),
                "json" => {
                    if let Ok(mut json_segments) =
                        serde_json::from_str::<Vec<MediaSegment>>(&content)
                    {
                        segments.append(&mut json_segments);
                    }
                }
                "txt" => segments.push(MediaSegment {
                    start_ms: 0,
                    end_ms: 0,
                    text: content,
                    kind: HitKind::Subtitle,
                    score: 1.0,
                }),
                _ => {}
            }
        }
        if let Some(embedded) = embedded_subtitles(path) {
            segments.extend(subtitle_segments(&embedded));
        }
        let has_timed_text = segments
            .iter()
            .skip(1)
            .any(|segment| !segment.text.trim().is_empty());
        if self.transcription_enabled && !has_timed_text {
            segments.extend(transcribe_media(
                path,
                info.family,
                self.speech_language,
                cancelled,
            ));
        }
        if info.family == FormatFamily::Video
            && self.frame_ocr_enabled
            && matches!(info.viewer, ViewerKind::Video)
        {
            segments.extend(video_frame_ocr(
                path,
                self.tesseract_executable.as_deref(),
                self.tesseract_languages.as_deref(),
                cancelled,
            ));
        }
        segments.sort_by_key(|segment| segment.start_ms);
        segments.dedup_by(|left, right| {
            left.start_ms == right.start_ms
                && left.end_ms == right.end_ms
                && normalize_subtitle_text(&left.text) == normalize_subtitle_text(&right.text)
        });

        Ok(Some(ExtractedDocument {
            document_id: DocumentId::from_relative_path(relative_path),
            path: path.to_path_buf(),
            relative_path: relative_path.to_path_buf(),
            viewer: info.viewer,
            pages: Vec::new(),
            media_segments: segments,
        }))
    }
}

fn transcribe_media(
    path: &Path,
    family: FormatFamily,
    language: SpeechLanguage,
    cancelled: &Arc<AtomicBool>,
) -> Vec<MediaSegment> {
    if cancelled.load(Ordering::Relaxed) {
        return Vec::new();
    }
    let configured = std::env::var_os("FIND_PLUS_SPEECH_MODEL").map(PathBuf::from);
    let model = configured
        .filter(|path| path.is_file())
        .unwrap_or_else(|| crate::model_data_dir().join("ggml-base.bin"));
    if !model.is_file() {
        return Vec::new();
    }
    let whisper = configured_executable("FIND_PLUS_WHISPER_CLI", "whisper-cli");
    let ffmpeg = configured_executable("FIND_PLUS_FFMPEG", "ffmpeg");
    transcribe_media_with_tools(path, family, language, cancelled, &whisper, &ffmpeg, &model)
}

fn transcribe_media_with_tools(
    path: &Path,
    family: FormatFamily,
    language: SpeechLanguage,
    cancelled: &Arc<AtomicBool>,
    whisper: &Path,
    ffmpeg: &Path,
    model: &Path,
) -> Vec<MediaSegment> {
    let Ok(temporary) = tempfile::tempdir() else {
        return Vec::new();
    };
    let audio_path = temporary.path().join("audio.wav");
    let output = Command::new(ffmpeg)
        .arg("-v")
        .arg("error")
        .arg("-i")
        .arg(path)
        .arg("-vn")
        .arg("-ac")
        .arg("1")
        .arg("-ar")
        .arg("16000")
        .arg("-c:a")
        .arg("pcm_s16le")
        .arg(&audio_path)
        .output();
    if !output.is_ok_and(|output| output.status.success()) || cancelled.load(Ordering::Relaxed) {
        return Vec::new();
    }
    let transcript_prefix = temporary.path().join("transcript");
    let output = Command::new(whisper)
        .arg("-m")
        .arg(model)
        .arg("-f")
        .arg(&audio_path)
        .arg("-oj")
        .arg("-of")
        .arg(&transcript_prefix)
        .arg("-l")
        .arg(language.whisper_code())
        .arg("-t")
        .arg("2")
        .arg("-bs")
        .arg("2")
        .arg("-bo")
        .arg("1")
        .arg("-np")
        .output();
    if !output.is_ok_and(|output| output.status.success()) {
        return Vec::new();
    }
    let Ok(bytes) = std::fs::read(transcript_prefix.with_extension("json")) else {
        return Vec::new();
    };
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return Vec::new();
    };
    let kind = match family {
        FormatFamily::Audio => HitKind::Audio,
        FormatFamily::Video => HitKind::Video,
        _ => HitKind::Subtitle,
    };
    json.get("transcription")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let offsets = item.get("offsets")?;
            let start_ms = offsets.get("from")?.as_u64()?;
            let end_ms = offsets.get("to")?.as_u64()?;
            let text = item.get("text")?.as_str()?.trim().to_owned();
            (!text.is_empty()).then_some(MediaSegment {
                start_ms,
                end_ms,
                text,
                kind,
                score: 1.0,
            })
        })
        .collect()
}

fn embedded_subtitles(path: &Path) -> Option<String> {
    let executable = configured_executable("FIND_PLUS_FFMPEG", "ffmpeg");
    let mut command = Command::new(executable);
    command
        .arg("-v")
        .arg("error")
        .arg("-i")
        .arg(path)
        .arg("-map")
        .arg("0:s:0")
        .arg("-f")
        .arg("srt")
        .arg("-");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
        .filter(|text| !text.trim().is_empty())
}

fn video_frame_ocr(
    path: &Path,
    tesseract_executable: Option<&str>,
    tesseract_languages: Option<&str>,
    cancelled: &Arc<AtomicBool>,
) -> Vec<MediaSegment> {
    if !ocr_available(tesseract_executable) {
        return Vec::new();
    }
    let Ok(temporary) = tempfile::tempdir() else {
        return Vec::new();
    };
    let interval = std::env::var("FIND_PLUS_VIDEO_FRAME_INTERVAL")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(10)
        .clamp(1, 3_600);
    let ffmpeg = configured_executable("FIND_PLUS_FFMPEG", "ffmpeg");
    let output_pattern = temporary.path().join("frame-%06d.jpg");
    let mut command = Command::new(ffmpeg);
    command
        .arg("-v")
        .arg("error")
        .arg("-i")
        .arg(path)
        .arg("-vf")
        .arg(format!(
            "fps=1/{interval},scale=1280:-2:force_original_aspect_ratio=decrease"
        ))
        .arg("-q:v")
        .arg("3")
        .arg(&output_pattern);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let Ok(output) = command.output() else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(temporary.path()) else {
        return Vec::new();
    };
    let mut frames = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "jpg"))
        .collect::<Vec<_>>();
    frames.sort();

    let executable = tesseract_executable
        .map(str::to_owned)
        .unwrap_or_else(ocr::executable);
    let languages = tesseract_languages
        .map(str::to_owned)
        .unwrap_or_else(ocr::languages);
    let mut segments = Vec::new();
    for (index, frame) in frames.into_iter().enumerate() {
        if cancelled.load(Ordering::Relaxed) {
            break;
        }
        let Ok(text) = ocr::recognize_image(&executable, &languages, &frame) else {
            continue;
        };
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let start_ms = index as u64 * interval * 1_000;
        segments.push(MediaSegment {
            start_ms,
            end_ms: start_ms.saturating_add(interval * 1_000),
            text: text.to_owned(),
            kind: HitKind::Video,
            score: 1.0,
        });
    }
    segments
}

fn ocr_available(explicit_executable: Option<&str>) -> bool {
    let executable = explicit_executable
        .map(str::to_owned)
        .unwrap_or_else(ocr::executable);
    Command::new(executable)
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

fn normalize_subtitle_text(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

fn media_label_and_tags(path: &Path) -> String {
    let mut text = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .to_owned();
    if let Ok(tagged_file) = lofty::read_from_path(path)
        && let Some(tag) = tagged_file.primary_tag()
    {
        for value in [tag.title(), tag.artist(), tag.album(), tag.genre()]
            .into_iter()
            .flatten()
        {
            text.push('\n');
            text.push_str(&value);
        }
    }
    text
}

fn media_hit_kind(family: FormatFamily) -> HitKind {
    match family {
        FormatFamily::Audio => HitKind::Audio,
        FormatFamily::Video => HitKind::Video,
        FormatFamily::Subtitle => HitKind::Subtitle,
        _ => HitKind::Text,
    }
}

fn sidecar_paths(media_path: &Path) -> Vec<PathBuf> {
    let Some(parent) = media_path.parent() else {
        return Vec::new();
    };
    let Some(stem) = media_path.file_stem().and_then(|stem| stem.to_str()) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(parent) else {
        return Vec::new();
    };

    let mut paths = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_stem()
                .and_then(|candidate| candidate.to_str())
                .is_some_and(|candidate| candidate.eq_ignore_ascii_case(stem))
                && path
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| {
                        matches!(
                            extension.to_ascii_lowercase().as_str(),
                            "srt" | "vtt" | "ass" | "ssa" | "txt" | "json"
                        )
                    })
        })
        .collect::<Vec<_>>();
    paths.sort();
    paths
}

/// One normalized subtitle or transcript cue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleCue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

fn subtitle_segments(content: &str) -> Vec<MediaSegment> {
    parse_subtitle(content)
        .into_iter()
        .map(|cue| MediaSegment {
            start_ms: cue.start_ms,
            end_ms: cue.end_ms,
            text: cue.text,
            kind: HitKind::Subtitle,
            score: 1.0,
        })
        .collect()
}

/// Parses SRT, WebVTT, ASS, and SSA cues.
pub fn parse_subtitle(content: &str) -> Vec<SubtitleCue> {
    static TIMESTAMPS: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let timestamps = TIMESTAMPS.get_or_init(|| {
        Regex::new(
            r"(?P<start>\d{1,2}:\d{2}(?::\d{2})?[.,]\d{2,3})\s*-->\s*(?P<end>\d{1,2}:\d{2}(?::\d{2})?[.,]\d{2,3})",
        )
        .expect("subtitle timestamp regex is valid")
    });

    let mut cues = Vec::new();
    let mut current: Option<(u64, u64, Vec<String>)> = None;
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if let Some(captures) = timestamps.captures(line) {
            flush_cue(&mut current, &mut cues);
            let start_ms = captures
                .name("start")
                .and_then(|value| parse_timestamp_ms(value.as_str()))
                .unwrap_or_default();
            let end_ms = captures
                .name("end")
                .and_then(|value| parse_timestamp_ms(value.as_str()))
                .unwrap_or(start_ms);
            current = Some((start_ms, end_ms, Vec::new()));
            continue;
        }

        if line.starts_with("Dialogue:") {
            flush_cue(&mut current, &mut cues);
            if let Some(cue) = parse_ass_dialogue(line) {
                cues.push(cue);
            }
            continue;
        }

        if line.is_empty() {
            flush_cue(&mut current, &mut cues);
        } else if let Some((_, _, lines)) = &mut current {
            lines.push(clean_subtitle_markup(line));
        }
    }
    flush_cue(&mut current, &mut cues);
    cues
}

fn parse_ass_dialogue(line: &str) -> Option<SubtitleCue> {
    let fields = line.splitn(10, ',').collect::<Vec<_>>();
    if fields.len() < 10 {
        return None;
    }
    let start_ms = parse_timestamp_ms(fields[1].trim())?;
    let end_ms = parse_timestamp_ms(fields[2].trim())?;
    let text = fields[9].trim();
    Some(SubtitleCue {
        start_ms,
        end_ms,
        text: clean_subtitle_markup(text),
    })
}

fn flush_cue(current: &mut Option<(u64, u64, Vec<String>)>, cues: &mut Vec<SubtitleCue>) {
    let Some((start_ms, end_ms, lines)) = current.take() else {
        return;
    };
    let text = lines.join("\n").trim().to_owned();
    if !text.is_empty() {
        cues.push(SubtitleCue {
            start_ms,
            end_ms,
            text,
        });
    }
}

fn clean_subtitle_markup(text: &str) -> String {
    static TAGS: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    TAGS.get_or_init(|| Regex::new(r"<[^>]+>|\{[^}]+\}").expect("subtitle markup regex is valid"))
        .replace_all(text, "")
        .trim()
        .to_owned()
}

fn parse_timestamp_ms(value: &str) -> Option<u64> {
    let normalized = value.replace(',', ".");
    let (time, fraction) = normalized.rsplit_once('.')?;
    let parts = time
        .split(':')
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let (hours, minutes, seconds) = match parts.as_slice() {
        [minutes, seconds] => (0, *minutes, *seconds),
        [hours, minutes, seconds] => (*hours, *minutes, *seconds),
        _ => return None,
    };
    let millis = match fraction.len() {
        1 => fraction.parse::<u64>().ok()? * 100,
        2 => fraction.parse::<u64>().ok()? * 10,
        _ => fraction.parse::<u64>().ok()?,
    };
    Some(((hours * 60 + minutes) * 60 + seconds) * 1_000 + millis.min(999))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::*;
    use crate::{SearchEvent, SearchQuery, SearchSession};

    #[test]
    fn srt_cues_keep_millisecond_timing_and_multiline_text() {
        let content = "1\n00:00:01,250 --> 00:00:03,500\n第一行\n第二行\n\n";

        let cues = parse_subtitle(content);

        assert_eq!(
            cues,
            [SubtitleCue {
                start_ms: 1_250,
                end_ms: 3_500,
                text: "第一行\n第二行".to_owned()
            }]
        );
    }

    #[test]
    fn webvtt_short_timestamps_are_supported() {
        let content = "WEBVTT\n\n00:01.000 --> 00:02.500\nhello\n";

        let cues = parse_subtitle(content);

        assert_eq!(cues[0].start_ms, 1_000);
        assert_eq!(cues[0].end_ms, 2_500);
    }

    #[test]
    fn ass_dialogue_is_parsed() {
        let content = "Dialogue: 0,0:00:04.00,0:00:06.50,Default,,0,0,0,,{\\b1}needle{\\b0}\n";

        let cues = parse_subtitle(content);

        assert_eq!(cues[0].start_ms, 4_000);
        assert_eq!(cues[0].text, "needle");
    }

    #[test]
    fn sidecar_subtitle_is_searchable_with_timecode() {
        let directory = tempdir().expect("workspace");
        fs::write(directory.path().join("meeting.mp3"), b"placeholder").expect("media");
        fs::write(
            directory.path().join("meeting.srt"),
            "1\n00:00:12,000 --> 00:00:15,000\nquarterly needle target\n",
        )
        .expect("subtitle");
        let session =
            SearchSession::start(SearchQuery::new(directory.path().to_path_buf(), "needle"))
                .expect("search");
        let mut location = None;
        while let Ok(event) = session
            .events
            .recv_timeout(std::time::Duration::from_secs(5))
        {
            if let SearchEvent::FileMatches { file, .. } = event
                && file.relative_path == Path::new("meeting.mp3")
            {
                location = file.matches.first().map(|matched| matched.location);
            }
        }
        session.wait();

        assert_eq!(
            location,
            Some(crate::MatchLocation::MediaRange {
                start_ms: 12_000,
                end_ms: 15_000
            })
        );
    }

    #[test]
    fn whisper_transcript_is_searchable_when_configured() {
        let Some(audio) = std::env::var_os("FIND_PLUS_TRANSCRIPTION_TEST_AUDIO").map(PathBuf::from)
        else {
            return;
        };
        let directory = tempdir().expect("transcription workspace");
        let path = directory.path().join("speech.wav");
        fs::copy(audio, &path).expect("copy speech fixture");
        let scanner = MediaScanner::new(None, None)
            .with_frame_ocr(false)
            .with_transcription(true);
        let document = scanner
            .extract(
                &path,
                Path::new("speech.wav"),
                16 * 1024 * 1024,
                &Arc::new(AtomicBool::new(false)),
            )
            .expect("extract")
            .expect("audio document");
        let country = document
            .media_segments
            .iter()
            .find(|segment| segment.text.to_ascii_lowercase().contains("country"))
            .expect("spoken country keyword");
        assert!(country.end_ms > country.start_ms);
    }

    #[cfg(unix)]
    #[test]
    fn selected_speech_language_is_passed_to_whisper() {
        use std::os::unix::fs::PermissionsExt;

        let directory = tempdir().expect("transcription workspace");
        let audio_path = directory.path().join("speech.wav");
        let model = directory.path().join("ggml-base.bin");
        let ffmpeg = directory.path().join("ffmpeg");
        let whisper = directory.path().join("whisper-cli");
        fs::write(&audio_path, b"audio").expect("audio fixture");
        fs::write(&model, b"model").expect("model fixture");
        fs::write(&ffmpeg, "#!/bin/sh\nexit 0\n").expect("fake ffmpeg");
        fs::write(
            &whisper,
            r#"#!/bin/sh
output=
language=
while [ "$#" -gt 0 ]; do
  case "$1" in
    -of) output="$2"; shift 2 ;;
    -l) language="$2"; shift 2 ;;
    *) shift ;;
  esac
done
[ -n "$output" ] || exit 1
printf '{"transcription":[{"offsets":{"from":1250,"to":3000},"text":"idioma %s"}]}' "$language" > "$output.json"
"#,
        )
        .expect("fake whisper");
        for executable in [&ffmpeg, &whisper] {
            let mut permissions = fs::metadata(executable)
                .expect("executable metadata")
                .permissions();
            permissions.set_mode(0o755);
            fs::set_permissions(executable, permissions).expect("executable mode");
        }

        let segments = transcribe_media_with_tools(
            &audio_path,
            FormatFamily::Audio,
            SpeechLanguage::Spanish,
            &Arc::new(AtomicBool::new(false)),
            &whisper,
            &ffmpeg,
            &model,
        );

        assert_eq!(segments.len(), 1);
        assert_eq!(segments[0].text, "idioma es");
        assert_eq!(segments[0].start_ms, 1_250);
        assert_eq!(segments[0].end_ms, 3_000);
    }
}
