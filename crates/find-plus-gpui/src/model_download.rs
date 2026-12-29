//! Cross-platform model list, resumable download, and progress reporting.

use std::fs::File;
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use find_plus_core::model_data_dir;
use sha2::{Digest, Sha256};

use crate::i18n::tr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelCategory {
    Image,
    Audio,
    Speech,
}

impl ModelCategory {
    pub const ALL: [Self; 3] = [Self::Image, Self::Audio, Self::Speech];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Audio => "audio",
            Self::Speech => "speech",
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Image => tr!("model.image_label"),
            Self::Audio => tr!("model.audio_label"),
            Self::Speech => tr!("model.speech_label"),
        }
    }

    pub fn description(self) -> String {
        match self {
            Self::Image => tr!("model.image_description"),
            Self::Audio => tr!("model.audio_description"),
            Self::Speech => tr!("model.speech_description"),
        }
    }

    pub fn total_bytes(self) -> u64 {
        artifacts(self).iter().map(|artifact| artifact.size).sum()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ModelDownloadState {
    Checking,
    NotInstalled,
    Downloading { bytes: u64, total: u64 },
    Installed,
    Uninstalling,
    Failed(String),
    UninstallFailed(String),
}

impl ModelDownloadState {
    pub fn progress(&self) -> f32 {
        match self {
            Self::Downloading { bytes, total } if *total > 0 => {
                (*bytes as f32 / *total as f32).clamp(0.0, 1.0)
            }
            Self::Installed => 1.0,
            Self::Checking => 0.0,
            Self::Downloading { .. }
            | Self::Uninstalling
            | Self::NotInstalled
            | Self::Failed(_)
            | Self::UninstallFailed(_) => 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ModelDownloadEvent {
    pub category: ModelCategory,
    pub state: ModelDownloadState,
}

#[derive(Debug, Clone, Copy)]
struct Artifact {
    relative_path: &'static str,
    url: &'static str,
    sha256: &'static str,
    size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModelRoute {
    ChinaMirror,
    AnycastMirror,
    Official,
}

impl ModelRoute {
    const ALL: [Self; 3] = [Self::ChinaMirror, Self::AnycastMirror, Self::Official];

    const fn base_url(self) -> &'static str {
        match self {
            Self::ChinaMirror => "https://hf-mirror.com/",
            Self::AnycastMirror => "https://hf-mirror.net/",
            Self::Official => "https://huggingface.co/",
        }
    }
}

pub fn model_root() -> PathBuf {
    model_data_dir()
}

pub fn installed_state_in_environment(category: ModelCategory) -> ModelDownloadState {
    let user_models = model_root();
    if installed_state(&user_models, category) == ModelDownloadState::Installed {
        return ModelDownloadState::Installed;
    }
    if let Some(runtime) = std::env::var_os("FIND_PLUS_RUNTIME_DIR")
        .map(PathBuf::from)
        .map(|path| path.join("models"))
        && installed_state(&runtime, category) == ModelDownloadState::Installed
    {
        return ModelDownloadState::Installed;
    }
    ModelDownloadState::NotInstalled
}

/// Returns whether the model has files installed in the application-managed user data directory.
pub fn user_model_installed(category: ModelCategory) -> bool {
    installed_state(&model_root(), category) == ModelDownloadState::Installed
}

pub fn installed_state(root: &Path, category: ModelCategory) -> ModelDownloadState {
    let artifacts = artifacts(category);
    if artifacts.iter().all(|artifact| {
        root.join(artifact.relative_path)
            .metadata()
            .is_ok_and(|metadata| metadata.len() == artifact.size)
    }) {
        ModelDownloadState::Installed
    } else {
        ModelDownloadState::NotInstalled
    }
}

/// Removes only the application-managed files for one model category.
///
/// Bundled runtime models and environment-variable overrides are never removed.
pub fn uninstall_model(root: &Path, category: ModelCategory) -> Result<(), String> {
    let mut removed_any = false;
    for artifact in artifacts(category) {
        let destination = root.join(artifact.relative_path);
        let partial = partial_path(&destination);
        for path in [&destination, &partial] {
            match std::fs::remove_file(path) {
                Ok(()) => removed_any = true,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(format!("could not remove {}: {error}", path.display())),
            }
        }
    }
    if removed_any {
        prune_empty_model_directories(root, artifacts(category));
    }
    Ok(())
}

pub fn download_model(root: &Path, category: ModelCategory, sender: Sender<ModelDownloadEvent>) {
    let artifacts = artifacts(category);
    let total = artifacts.iter().map(|artifact| artifact.size).sum::<u64>();
    let route_order = automatic_route_order(artifacts[0].url);
    let mut completed = 0_u64;
    for &artifact in artifacts {
        if let Err(error) = download_artifact(
            root,
            artifact,
            completed,
            total,
            category,
            &route_order,
            &sender,
        ) {
            let _ = sender.send(ModelDownloadEvent {
                category,
                state: ModelDownloadState::Failed(error),
            });
            return;
        }
        completed = completed.saturating_add(artifact.size);
        let _ = sender.send(ModelDownloadEvent {
            category,
            state: ModelDownloadState::Downloading {
                bytes: completed,
                total,
            },
        });
    }
    let _ = sender.send(ModelDownloadEvent {
        category,
        state: ModelDownloadState::Installed,
    });
}

fn download_artifact(
    root: &Path,
    artifact: Artifact,
    completed: u64,
    total: u64,
    category: ModelCategory,
    route_order: &[ModelRoute],
    sender: &Sender<ModelDownloadEvent>,
) -> Result<(), String> {
    let destination = root.join(artifact.relative_path);
    if destination
        .metadata()
        .is_ok_and(|metadata| metadata.len() == artifact.size)
        && sha256_file(&destination)? == artifact.sha256
    {
        return Ok(());
    }
    let partial = partial_path(&destination);
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }

    let mut partial_size = partial.metadata().map_or(0, |metadata| metadata.len());
    if partial_size > artifact.size {
        std::fs::remove_file(&partial).map_err(|error| error.to_string())?;
        partial_size = 0;
    }
    if partial_size == artifact.size {
        if sha256_file(&partial)? == artifact.sha256 {
            install_partial(&partial, &destination)?;
            return Ok(());
        }
        std::fs::remove_file(&partial).map_err(|error| error.to_string())?;
        partial_size = 0;
    }
    let _ = sender.send(ModelDownloadEvent {
        category,
        state: ModelDownloadState::Downloading {
            bytes: completed.saturating_add(partial_size),
            total,
        },
    });

    let urls = artifact_urls(artifact.url, route_order);
    download_from_urls(&urls, &partial, completed, total, category, sender)?;
    let actual_size = partial.metadata().map_err(|error| error.to_string())?.len();
    if actual_size != artifact.size {
        return Err(format!(
            "incomplete download: expected {} bytes, received {actual_size}",
            artifact.size
        ));
    }
    if sha256_file(&partial)? != artifact.sha256 {
        let _ = std::fs::remove_file(&partial);
        return Err(format!("checksum mismatch: {}", artifact.relative_path));
    }
    install_partial(&partial, &destination)
}

fn download_from_urls(
    urls: &[String],
    partial: &Path,
    completed: u64,
    total: u64,
    category: ModelCategory,
    sender: &Sender<ModelDownloadEvent>,
) -> Result<(), String> {
    let mut last_error = String::new();
    let mut succeeded = false;
    'rounds: for round in 0..2 {
        for url in urls {
            match download_once_url(url, partial, completed, total, category, sender) {
                Ok(()) => {
                    succeeded = true;
                    break 'rounds;
                }
                Err(error) => {
                    last_error = error;
                }
            }
        }
        if round == 0 {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    if !succeeded {
        return Err(if last_error.is_empty() {
            format!("download failed: {}", partial.display())
        } else {
            last_error
        });
    }
    Ok(())
}

fn download_once_url(
    url: &str,
    partial: &Path,
    completed: u64,
    total: u64,
    category: ModelCategory,
    sender: &Sender<ModelDownloadEvent>,
) -> Result<(), String> {
    let partial_size = partial.metadata().map_or(0, |metadata| metadata.len());
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .user_agent("find-plus/0.1")
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_per_read(Some(Duration::from_secs(30)))
        .build();
    let agent: ureq::Agent = config.into();
    let mut request = agent.get(url).header("Accept-Encoding", "identity");
    if partial_size > 0 {
        request = request.header("Range", format!("bytes={partial_size}-"));
    }
    let mut response = request.call().map_err(|error| error.to_string())?;
    let status = response.status().as_u16();
    if status == 416 && completed.saturating_add(partial_size) == total {
        return Ok(());
    }
    if !(200..=299).contains(&status) {
        return Err(format!("download failed with HTTP {status} for {url}"));
    }
    let resume = status == 206 && partial_size > 0;
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .append(resume)
        .truncate(!resume)
        .open(partial)
        .map_err(|error| error.to_string())?;
    let mut reader = response.body_mut().with_config().reader();
    let mut buffer = [0_u8; 64 * 1024];
    let mut written = if resume { partial_size } else { 0 };
    let mut last_report = Instant::now();
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])
            .map_err(|error| error.to_string())?;
        written = written.saturating_add(read as u64);
        if last_report.elapsed() >= Duration::from_millis(200) {
            let _ = sender.send(ModelDownloadEvent {
                category,
                state: ModelDownloadState::Downloading {
                    bytes: completed.saturating_add(written).min(total),
                    total,
                },
            });
            last_report = Instant::now();
        }
    }
    file.flush().map_err(|error| error.to_string())?;
    file.sync_all().map_err(|error| error.to_string())?;
    let _ = sender.send(ModelDownloadEvent {
        category,
        state: ModelDownloadState::Downloading {
            bytes: completed.saturating_add(written).min(total),
            total,
        },
    });
    Ok(())
}

fn automatic_route_order(url: &str) -> Vec<ModelRoute> {
    const OFFICIAL_HOST: &str = "https://huggingface.co/";

    let Some(path) = url.strip_prefix(OFFICIAL_HOST) else {
        return ModelRoute::ALL.to_vec();
    };
    let probes = std::thread::scope(|scope| {
        let probes = ModelRoute::ALL
            .into_iter()
            .map(|route| {
                let url = format!("{}{path}", route.base_url());
                (route, scope.spawn(move || probe_endpoint(&url)))
            })
            .collect::<Vec<_>>();
        probes
            .into_iter()
            .map(|(route, handle)| (route, handle.join().ok().flatten()))
            .collect::<Vec<_>>()
    });
    rank_route_probes(probes)
}

fn probe_endpoint(url: &str) -> Option<Duration> {
    let started = Instant::now();
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .user_agent("find-plus/0.1")
        .timeout_connect(Some(Duration::from_secs(4)))
        .timeout_recv_response(Some(Duration::from_secs(4)))
        .timeout_per_read(Some(Duration::from_secs(4)))
        .build();
    let agent: ureq::Agent = config.into();
    let response = agent
        .get(url)
        .header("Accept-Encoding", "identity")
        .header("Range", "bytes=0-0")
        .call()
        .ok()?;
    (200..=299)
        .contains(&response.status().as_u16())
        .then(|| started.elapsed())
}

fn rank_route_probes(probes: Vec<(ModelRoute, Option<Duration>)>) -> Vec<ModelRoute> {
    let mut reachable = probes
        .iter()
        .filter_map(|(route, latency)| latency.map(|latency| (*route, latency)))
        .collect::<Vec<_>>();
    reachable.sort_by_key(|(_, latency)| *latency);
    let unreachable = probes
        .iter()
        .filter_map(|(route, latency)| latency.is_none().then_some(*route));
    reachable
        .into_iter()
        .map(|(route, _)| route)
        .chain(unreachable)
        .collect()
}

fn artifact_urls(url: &str, route_order: &[ModelRoute]) -> Vec<String> {
    const OFFICIAL_HOST: &str = "https://huggingface.co/";

    let Some(path) = url.strip_prefix(OFFICIAL_HOST) else {
        return vec![url.to_owned()];
    };
    route_order
        .iter()
        .map(|route| format!("{}{path}", route.base_url()))
        .collect()
}

fn install_partial(partial: &Path, destination: &Path) -> Result<(), String> {
    if destination.exists() {
        std::fs::remove_file(destination).map_err(|error| error.to_string())?;
    }
    std::fs::rename(partial, destination).map_err(|error| error.to_string())
}

fn partial_path(destination: &Path) -> PathBuf {
    destination.with_extension(format!(
        "{}part",
        destination
            .extension()
            .and_then(|extension| extension.to_str())
            .map_or(String::new(), |extension| format!("{extension}."))
    ))
}

fn prune_empty_model_directories(root: &Path, artifacts: &[Artifact]) {
    let mut directories = artifacts
        .iter()
        .filter_map(|artifact| {
            root.join(artifact.relative_path)
                .parent()
                .map(Path::to_path_buf)
        })
        .collect::<Vec<_>>();
    directories.sort_by_key(|path| std::cmp::Reverse(path.components().count()));
    directories.dedup();
    for directory in directories {
        if directory == root || !directory.starts_with(root) {
            continue;
        }
        if directory
            .read_dir()
            .is_ok_and(|mut entries| entries.next().is_none())
        {
            let _ = std::fs::remove_dir(directory);
        }
    }
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|error| error.to_string())?;
    let mut digest = Sha256::new();
    let mut buffer = [0_u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        digest.update(&buffer[..read]);
    }
    Ok(digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn artifacts(category: ModelCategory) -> &'static [Artifact] {
    match category {
        ModelCategory::Image => &[
            Artifact {
                relative_path: "siglip2/vision_model_int8.onnx",
                url: "https://huggingface.co/onnx-community/siglip2-base-patch16-224-ONNX/resolve/ba1f3b0843f24bc5417d38e19c37b287d719b2f4/onnx/vision_model_int8.onnx",
                sha256: "0dd31785a2713f1113ef2272472165c69d580473dae38d7b47568ac587795e70",
                size: 94_553_333,
            },
            Artifact {
                relative_path: "siglip2/text_model_int8.onnx",
                url: "https://huggingface.co/onnx-community/siglip2-base-patch16-224-ONNX/resolve/ba1f3b0843f24bc5417d38e19c37b287d719b2f4/onnx/text_model_int8.onnx",
                sha256: "3a0603d3a00c05a80a6ded4743c16aaac7b1e62cdcc7e362e7ce418659b96400",
                size: 283_438_275,
            },
            Artifact {
                relative_path: "siglip2/tokenizer.json",
                url: "https://huggingface.co/onnx-community/siglip2-base-patch16-224-ONNX/resolve/ba1f3b0843f24bc5417d38e19c37b287d719b2f4/tokenizer.json",
                sha256: "cb9140fae3ac5122c972d37adf83e1248471a38147ad76f8215c8872c6fd8322",
                size: 34_363_039,
            },
            Artifact {
                relative_path: "siglip2/tokenizer_config.json",
                url: "https://huggingface.co/onnx-community/siglip2-base-patch16-224-ONNX/resolve/ba1f3b0843f24bc5417d38e19c37b287d719b2f4/tokenizer_config.json",
                sha256: "7c3a247599e741bceba1a3fe0285aea88d1044dc1fad2caa1e48cdd9fd25f630",
                size: 47_240,
            },
            Artifact {
                relative_path: "siglip2/config.json",
                url: "https://huggingface.co/onnx-community/siglip2-base-patch16-224-ONNX/resolve/ba1f3b0843f24bc5417d38e19c37b287d719b2f4/config.json",
                sha256: "e43a9f7692d3819886a82cb2097048258d444f123c67d37ec825f9345b019cf2",
                size: 435,
            },
            Artifact {
                relative_path: "siglip2/preprocessor_config.json",
                url: "https://huggingface.co/onnx-community/siglip2-base-patch16-224-ONNX/resolve/ba1f3b0843f24bc5417d38e19c37b287d719b2f4/preprocessor_config.json",
                sha256: "9b36b57ebaf20f09bf4c22100ccc21877ea6bfe5aead0c00c59f8af8ccefacfc",
                size: 394,
            },
            Artifact {
                relative_path: "siglip2/special_tokens_map.json",
                url: "https://huggingface.co/onnx-community/siglip2-base-patch16-224-ONNX/resolve/ba1f3b0843f24bc5417d38e19c37b287d719b2f4/special_tokens_map.json",
                sha256: "baec30ea10906f16adb8c18af7a34023002c1746542612b8b41c9f09e1351351",
                size: 636,
            },
        ],
        ModelCategory::Audio => &[
            Artifact {
                relative_path: "clap/audio_model_quantized.onnx",
                url: "https://huggingface.co/Xenova/larger_clap_general/resolve/d78c3994912c441f0151a5cc44d86f6b7bf4c861/onnx/audio_model_quantized.onnx",
                sha256: "320b831d0043d36aa8cfad0f36b64b7c597fa9ff01a5a9b505e37632923cf9ac",
                size: 78_155_433,
            },
            Artifact {
                relative_path: "clap/text_model_quantized.onnx",
                url: "https://huggingface.co/Xenova/larger_clap_general/resolve/d78c3994912c441f0151a5cc44d86f6b7bf4c861/onnx/text_model_quantized.onnx",
                sha256: "045614ce697750cf8876cb965ebfad3ef2d0ae7900dda897d7569f7be86521cd",
                size: 126_603_263,
            },
            Artifact {
                relative_path: "clap/tokenizer.json",
                url: "https://huggingface.co/Xenova/larger_clap_general/resolve/d78c3994912c441f0151a5cc44d86f6b7bf4c861/tokenizer.json",
                sha256: "dc239041d98de27ffc3975473a1a23e3db4c937b23c138c38bbc66588bd247e5",
                size: 2_108_774,
            },
            Artifact {
                relative_path: "clap/tokenizer_config.json",
                url: "https://huggingface.co/Xenova/larger_clap_general/resolve/d78c3994912c441f0151a5cc44d86f6b7bf4c861/tokenizer_config.json",
                sha256: "2c964a338683aec3695ea37687271e75b40905233f5d2a5bbb9be8cb40c4d0a0",
                size: 1_392,
            },
            Artifact {
                relative_path: "clap/vocab.json",
                url: "https://huggingface.co/Xenova/larger_clap_general/resolve/d78c3994912c441f0151a5cc44d86f6b7bf4c861/vocab.json",
                sha256: "ed19656ea1707df69134c4af35c8ceda2cc9860bf2c3495026153a133670ab5e",
                size: 798_293,
            },
            Artifact {
                relative_path: "clap/config.json",
                url: "https://huggingface.co/Xenova/larger_clap_general/resolve/d78c3994912c441f0151a5cc44d86f6b7bf4c861/config.json",
                sha256: "b8c3a259af1c9eee98570630d81881974a368364886678d9c6b04c6d15874837",
                size: 587,
            },
            Artifact {
                relative_path: "clap/preprocessor_config.json",
                url: "https://huggingface.co/Xenova/larger_clap_general/resolve/d78c3994912c441f0151a5cc44d86f6b7bf4c861/preprocessor_config.json",
                sha256: "9739f58296aa6f9ac18008fd0150fb2649bc554985fbde86d0a4041c882ac753",
                size: 541,
            },
            Artifact {
                relative_path: "clap/quantize_config.json",
                url: "https://huggingface.co/Xenova/larger_clap_general/resolve/d78c3994912c441f0151a5cc44d86f6b7bf4c861/quantize_config.json",
                sha256: "9b2567f713ec66421f54e085753bcccf26f67d1405eb624d4a58e0e9c64e8a76",
                size: 3_072,
            },
            Artifact {
                relative_path: "clap/special_tokens_map.json",
                url: "https://huggingface.co/Xenova/larger_clap_general/resolve/d78c3994912c441f0151a5cc44d86f6b7bf4c861/special_tokens_map.json",
                sha256: "8c785abebea9ae3257b61681b4e6fd8365ceafde980c21970d001e834cf10835",
                size: 964,
            },
        ],
        ModelCategory::Speech => &[Artifact {
            relative_path: "ggml-base.bin",
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin",
            sha256: "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe",
            size: 147_951_465,
        }],
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn installed_state_checks_every_model_artifact() {
        let directory = tempfile::tempdir().expect("model pack");
        for artifact in artifacts(ModelCategory::Image) {
            let path = directory.path().join(artifact.relative_path);
            std::fs::create_dir_all(path.parent().expect("parent")).expect("model directory");
            File::create(path)
                .and_then(|file| file.set_len(artifact.size))
                .expect("sparse model file");
        }
        assert_eq!(
            installed_state(directory.path(), ModelCategory::Image),
            ModelDownloadState::Installed
        );
        let first = directory
            .path()
            .join(artifacts(ModelCategory::Image)[0].relative_path);
        std::fs::remove_file(first).expect("remove model");
        assert_eq!(
            installed_state(directory.path(), ModelCategory::Image),
            ModelDownloadState::NotInstalled
        );
    }

    #[test]
    fn uninstall_removes_only_the_selected_model_files() {
        let directory = tempfile::tempdir().expect("model uninstall workspace");
        for artifact in artifacts(ModelCategory::Image)
            .iter()
            .chain(artifacts(ModelCategory::Audio))
        {
            let path = directory.path().join(artifact.relative_path);
            std::fs::create_dir_all(path.parent().expect("model parent")).expect("model directory");
            std::fs::write(&path, b"fixture").expect("model file");
        }
        let partial = partial_path(
            &directory
                .path()
                .join(artifacts(ModelCategory::Image)[0].relative_path),
        );
        std::fs::write(&partial, b"partial").expect("partial model file");

        uninstall_model(directory.path(), ModelCategory::Image).expect("uninstall image model");

        assert!(
            artifacts(ModelCategory::Image)
                .iter()
                .all(|artifact| !directory.path().join(artifact.relative_path).exists())
        );
        assert!(!partial.exists());
        assert!(
            artifacts(ModelCategory::Audio)
                .iter()
                .all(|artifact| directory.path().join(artifact.relative_path).is_file())
        );
    }

    #[test]
    fn uninstall_ignores_missing_files() {
        let directory = tempfile::tempdir().expect("empty model workspace");

        uninstall_model(directory.path(), ModelCategory::Speech)
            .expect("missing model files are already uninstalled");
    }

    #[test]
    fn progress_is_clamped() {
        assert_eq!(
            ModelDownloadState::Downloading {
                bytes: 50,
                total: 100
            }
            .progress(),
            0.5
        );
        assert_eq!(ModelDownloadState::Installed.progress(), 1.0);
        assert_eq!(ModelDownloadState::Checking.progress(), 0.0);
    }

    #[test]
    fn native_downloader_resumes_existing_partial_file() {
        let directory = tempfile::tempdir().expect("download workspace");
        let partial = directory.path().join("model.part");
        std::fs::write(&partial, b"hello ").expect("write partial");

        let listener = TcpListener::bind("127.0.0.1:0").expect("local HTTP listener");
        let address = listener.local_addr().expect("listener address");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept request");
            let mut request = [0_u8; 4096];
            let read = stream.read(&mut request).expect("read request");
            let request = String::from_utf8_lossy(&request[..read]).to_ascii_lowercase();
            assert!(request.contains("range: bytes=6-"));
            stream
                .write_all(
                    b"HTTP/1.1 206 Partial Content\r\nContent-Length: 5\r\nContent-Range: bytes 6-10/11\r\nConnection: close\r\n\r\nworld",
                )
                .expect("write response");
        });

        let (sender, receiver) = std::sync::mpsc::channel();
        download_once_url(
            &format!("http://{address}/model.bin"),
            &partial,
            0,
            11,
            ModelCategory::Speech,
            &sender,
        )
        .expect("resume download");
        server.join().expect("server thread");

        assert_eq!(
            std::fs::read(&partial).expect("download bytes"),
            b"hello world"
        );
        assert!(receiver.try_iter().any(|event| {
            matches!(
                event.state,
                ModelDownloadState::Downloading { bytes, total: 11 } if bytes <= 11
            )
        }));
    }

    #[test]
    fn downloader_switches_to_the_next_route_after_an_http_failure() {
        let directory = tempfile::tempdir().expect("download workspace");
        let partial = directory.path().join("model.part");

        let failed_listener = TcpListener::bind("127.0.0.1:0").expect("failed route listener");
        let failed_address = failed_listener.local_addr().expect("failed route address");
        let failed_server = std::thread::spawn(move || {
            let (mut stream, _) = failed_listener.accept().expect("accept failed route");
            let mut request = [0_u8; 4096];
            let _read = stream.read(&mut request).expect("read failed request");
            stream
                .write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .expect("write failed response");
        });

        let healthy_listener = TcpListener::bind("127.0.0.1:0").expect("healthy route listener");
        let healthy_address = healthy_listener
            .local_addr()
            .expect("healthy route address");
        let healthy_server = std::thread::spawn(move || {
            let (mut stream, _) = healthy_listener.accept().expect("accept healthy route");
            let mut request = [0_u8; 4096];
            let _read = stream.read(&mut request).expect("read healthy request");
            stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nmodel",
                )
                .expect("write healthy response");
        });

        let (sender, _receiver) = std::sync::mpsc::channel();
        download_from_urls(
            &[
                format!("http://{failed_address}/model.bin"),
                format!("http://{healthy_address}/model.bin"),
            ],
            &partial,
            0,
            5,
            ModelCategory::Speech,
            &sender,
        )
        .expect("fallback route downloads the file");
        failed_server.join().expect("failed route thread");
        healthy_server.join().expect("healthy route thread");

        assert_eq!(std::fs::read(&partial).expect("downloaded bytes"), b"model");
    }

    #[test]
    fn automatic_model_urls_try_all_supported_routes() {
        let urls = artifact_urls(
            "https://huggingface.co/org/model/resolve/main/model.onnx",
            &ModelRoute::ALL,
        );
        assert_eq!(
            urls,
            vec![
                "https://hf-mirror.com/org/model/resolve/main/model.onnx".to_owned(),
                "https://hf-mirror.net/org/model/resolve/main/model.onnx".to_owned(),
                "https://huggingface.co/org/model/resolve/main/model.onnx".to_owned()
            ]
        );
    }

    #[test]
    fn route_probes_prefer_the_fastest_reachable_endpoint() {
        let routes = rank_route_probes(vec![
            (ModelRoute::ChinaMirror, Some(Duration::from_millis(80))),
            (ModelRoute::AnycastMirror, None),
            (ModelRoute::Official, Some(Duration::from_millis(20))),
        ]);
        assert_eq!(
            routes,
            vec![
                ModelRoute::Official,
                ModelRoute::ChinaMirror,
                ModelRoute::AnycastMirror
            ]
        );
    }
}
