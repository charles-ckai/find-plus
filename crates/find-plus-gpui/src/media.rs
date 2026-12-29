use std::ffi::OsStr;
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[cfg(test)]
use std::time::Duration;

use find_plus_core::{DocumentId, configured_executable};
use gpui_kit::RenderImage;

pub(crate) const VIDEO_FRAME_WIDTH: u32 = 960;
pub(crate) const VIDEO_FRAME_HEIGHT: u32 = 540;
const VIDEO_FRAME_BYTES: usize = (VIDEO_FRAME_WIDTH * VIDEO_FRAME_HEIGHT * 4) as usize;
const VIDEO_FPS: u64 = 15;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn hidden_command(program: impl AsRef<OsStr>) -> Command {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let mut command = Command::new(program);
        command.creation_flags(CREATE_NO_WINDOW);
        command
    }
    #[cfg(not(target_os = "windows"))]
    {
        Command::new(program)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct MediaMetadata {
    pub(crate) duration_ms: Option<u64>,
    pub(crate) width: Option<u32>,
    pub(crate) height: Option<u32>,
}

pub(crate) fn probe_media(path: &Path) -> MediaMetadata {
    let executable = ffmpeg_executable();
    let Ok(output) = hidden_command(executable)
        .arg("-hide_banner")
        .arg("-i")
        .arg(path)
        .output()
    else {
        return MediaMetadata::default();
    };
    let stderr = String::from_utf8_lossy(&output.stderr);
    let duration_ms = stderr
        .lines()
        .find_map(|line| line.trim().strip_prefix("Duration:"))
        .and_then(|duration| duration.trim().split(',').next())
        .and_then(parse_duration);
    let dimensions = stderr
        .lines()
        .find(|line| line.contains("Video:"))
        .and_then(parse_video_dimensions);
    MediaMetadata {
        duration_ms,
        width: dimensions.map(|(width, _)| width),
        height: dimensions.map(|(_, height)| height),
    }
}

pub(crate) struct MediaPlayback {
    pub(crate) document_id: DocumentId,
    pub(crate) start_position_ms: u64,
    pub(crate) duration_ms: Option<u64>,
    started_at: Instant,
    frame_receiver: Option<Receiver<Arc<RenderImage>>>,
    processes: Vec<Child>,
}

impl MediaPlayback {
    pub(crate) fn start(
        document_id: DocumentId,
        path: &Path,
        is_video: bool,
        position_ms: u64,
        duration_ms: Option<u64>,
    ) -> Result<Self, String> {
        let executable = ffmpeg_executable();
        let position = format!("{:.3}", position_ms as f64 / 1_000.0);
        let mut processes = Vec::new();
        let frame_receiver = if is_video {
            let mut child = hidden_command(&executable)
                .arg("-v")
                .arg("error")
                .arg("-re")
                .arg("-ss")
                .arg(&position)
                .arg("-i")
                .arg(path)
                .arg("-an")
                .arg("-vf")
                .arg(format!(
                    "fps={VIDEO_FPS},scale={VIDEO_FRAME_WIDTH}:{VIDEO_FRAME_HEIGHT}:force_original_aspect_ratio=decrease,pad={VIDEO_FRAME_WIDTH}:{VIDEO_FRAME_HEIGHT}:(ow-iw)/2:(oh-ih)/2"
                ))
                .arg("-pix_fmt")
                .arg("rgba")
                .arg("-f")
                .arg("rawvideo")
                .arg("pipe:1")
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|error| format!("failed to start video decoder: {error}"))?;
            let stdout = child
                .stdout
                .take()
                .ok_or_else(|| "video decoder did not expose stdout".to_owned())?;
            let (sender, receiver) = sync_channel(3);
            spawn_frame_reader(stdout, sender);
            processes.push(child);
            Some(receiver)
        } else {
            None
        };

        let audio = start_audio_playback(path, &position);
        if let Ok(child) = audio {
            processes.push(child);
        }

        if processes.is_empty() {
            return Err("FFmpeg did not start a media playback process".to_owned());
        }

        Ok(Self {
            document_id,
            start_position_ms: position_ms,
            duration_ms,
            started_at: Instant::now(),
            frame_receiver,
            processes,
        })
    }

    pub(crate) fn position_ms(&self) -> u64 {
        let elapsed = self.started_at.elapsed().as_millis() as u64;
        let position = self.start_position_ms.saturating_add(elapsed);
        self.duration_ms
            .map_or(position, |duration| position.min(duration))
    }

    pub(crate) fn latest_frame(&self) -> Option<Arc<RenderImage>> {
        let receiver = self.frame_receiver.as_ref()?;
        let mut latest = None;
        while let Ok(frame) = receiver.try_recv() {
            latest = Some(frame);
        }
        latest
    }

    pub(crate) fn is_finished(&mut self) -> bool {
        if self
            .duration_ms
            .is_some_and(|duration| self.position_ms() >= duration)
        {
            return true;
        }
        self.processes
            .iter_mut()
            .all(|process| !matches!(process.try_wait(), Ok(None)))
    }

    pub(crate) fn stop(mut self) {
        stop_processes(&mut self.processes);
    }
}

impl Drop for MediaPlayback {
    fn drop(&mut self) {
        stop_processes(&mut self.processes);
    }
}

fn spawn_frame_reader(
    mut stdout: impl Read + Send + 'static,
    sender: SyncSender<Arc<RenderImage>>,
) {
    std::thread::Builder::new()
        .name("find-plus-video-frame".to_owned())
        .spawn(move || {
            let mut bytes = vec![0_u8; VIDEO_FRAME_BYTES];
            while stdout.read_exact(&mut bytes).is_ok() {
                let Some(buffer) = image::RgbaImage::from_raw(
                    VIDEO_FRAME_WIDTH,
                    VIDEO_FRAME_HEIGHT,
                    bytes.clone(),
                ) else {
                    break;
                };
                let frame = crate::render_image::from_rgba(buffer);
                if sender.try_send(frame).is_err() {
                    // Keep decoding and discard stale frames when the UI is behind.
                }
            }
        })
        .ok();
}

fn stop_processes(processes: &mut Vec<Child>) {
    if processes.is_empty() {
        return;
    }
    let pending = Arc::new(Mutex::new(std::mem::take(processes)));
    let worker_pending = Arc::clone(&pending);
    match std::thread::Builder::new()
        .name("find-plus-media-stop".to_owned())
        .spawn(move || {
            let mut processes = worker_pending
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            for process in processes.iter_mut() {
                let _ = process.kill();
                let _ = process.wait();
            }
            processes.clear();
        }) {
        Ok(_) => {}
        Err(_) => {
            let mut processes = pending
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            for process in processes.iter_mut() {
                let _ = process.kill();
                let _ = process.wait();
            }
            processes.clear();
        }
    }
}

fn ffmpeg_executable() -> std::path::PathBuf {
    configured_executable("FIND_PLUS_FFMPEG", "ffmpeg")
}

fn ffplay_executable() -> std::path::PathBuf {
    configured_executable("FIND_PLUS_FFPLAY", "ffplay")
}

fn start_audio_playback(path: &Path, position: &str) -> std::io::Result<Child> {
    let playback = hidden_command(ffplay_executable())
        .arg("-loglevel")
        .arg("error")
        .arg("-nodisp")
        .arg("-autoexit")
        .arg("-vn")
        .arg("-ss")
        .arg(position)
        .arg("-i")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if playback.is_ok() || !cfg!(target_os = "linux") {
        return playback;
    }

    hidden_command(ffmpeg_executable())
        .arg("-v")
        .arg("error")
        .arg("-ss")
        .arg(position)
        .arg("-i")
        .arg(path)
        .arg("-vn")
        .arg("-f")
        .arg("pulse")
        .arg("-device")
        .arg("default")
        .arg("default")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
}

fn parse_duration(value: &str) -> Option<u64> {
    let (hours, rest) = value.trim().split_once(':')?;
    let (minutes, rest) = rest.split_once(':')?;
    let (seconds, millis) = rest.split_once('.').unwrap_or((rest, "0"));
    let hours = hours.parse::<u64>().ok()?;
    let minutes = minutes.parse::<u64>().ok()?;
    let seconds = seconds.parse::<u64>().ok()?;
    let millis = format!("{millis:0<3}")
        .get(..3)
        .and_then(|millis| millis.parse::<u64>().ok())?;
    Some(
        hours
            .saturating_mul(3_600_000)
            .saturating_add(minutes.saturating_mul(60_000))
            .saturating_add(seconds.saturating_mul(1_000))
            .saturating_add(millis),
    )
}

fn parse_video_dimensions(line: &str) -> Option<(u32, u32)> {
    line.split(|character: char| {
        character.is_whitespace() || matches!(character, ',' | '[' | ']' | '(' | ')')
    })
    .find_map(|part| {
        let (width, height) = part.split_once('x')?;
        Some((width.parse::<u32>().ok()?, height.parse::<u32>().ok()?))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_media_duration() {
        assert_eq!(parse_duration("00:01:02.345"), Some(62_345));
        assert_eq!(parse_duration("01:00:00.5"), Some(3_600_500));
    }

    #[test]
    fn parses_video_dimensions() {
        assert_eq!(
            parse_video_dimensions("  Stream #0:0: Video: h264, yuv420p, 1280x720, 30 fps"),
            Some((1280, 720))
        );
    }

    #[test]
    fn playback_position_never_exceeds_duration() {
        let playback = MediaPlayback {
            document_id: DocumentId::new("test"),
            start_position_ms: 5_000,
            duration_ms: Some(5_000),
            started_at: Instant::now() - Duration::from_secs(2),
            frame_receiver: None,
            processes: Vec::new(),
        };
        assert_eq!(playback.position_ms(), 5_000);
    }
}
