//! Cross-platform model list, resumable download, and progress reporting.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;
use std::time::Duration;

use find_plus_core::model_data_dir;
use sha2::{Digest, Sha256};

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

    pub const fn label(self) -> &'static str {
        match self {
            Self::Image => "图像理解模型",
            Self::Audio => "声音事件模型（预留）",
            Self::Speech => "语音识别模型",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Image => "搜索狗、汽车、人物等图像和视频画面内容",
            Self::Audio => "为狗叫、掌声、音乐等声音事件检索预留；当前语音搜索使用语音识别模型",
            Self::Speech => "搜索音频和视频中实际说出的词语",
        }
    }

    pub fn total_bytes(self) -> u64 {
        artifacts(self).iter().map(|artifact| artifact.size).sum()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ModelDownloadState {
    NotInstalled,
    Downloading { bytes: u64, total: u64 },
    Installed,
    Failed(String),
}

impl ModelDownloadState {
    pub fn progress(&self) -> f32 {
        match self {
            Self::Downloading { bytes, total } if *total > 0 => {
                (*bytes as f32 / *total as f32).clamp(0.0, 1.0)
            }
            Self::Installed => 1.0,
            Self::Downloading { .. } | Self::NotInstalled | Self::Failed(_) => 0.0,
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

pub fn download_model(root: &Path, category: ModelCategory, sender: Sender<ModelDownloadEvent>) {
    let artifacts = artifacts(category);
    let total = artifacts.iter().map(|artifact| artifact.size).sum::<u64>();
    let mut completed = 0_u64;
    for &artifact in artifacts {
        if let Err(error) = download_artifact(root, artifact, completed, total, category, &sender) {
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
    let partial = destination.with_extension(format!(
        "{}part",
        destination
            .extension()
            .and_then(|extension| extension.to_str())
            .map_or(String::new(), |extension| format!("{extension}."))
    ));
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }

    let partial_size = partial.metadata().map_or(0, |metadata| metadata.len());
    let _ = sender.send(ModelDownloadEvent {
        category,
        state: ModelDownloadState::Downloading {
            bytes: completed.saturating_add(partial_size),
            total,
        },
    });
    let mut child = Command::new("curl")
        .arg("--fail")
        .arg("--location")
        .arg("--silent")
        .arg("--show-error")
        .arg("--retry")
        .arg("3")
        .arg("--connect-timeout")
        .arg("20")
        .arg("--continue-at")
        .arg("-")
        .arg("--output")
        .arg(&partial)
        .arg(artifact.url)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("failed to start curl: {error}"))?;
    loop {
        if child
            .try_wait()
            .map_err(|error| error.to_string())?
            .is_some()
        {
            break;
        }
        let partial_size = partial.metadata().map_or(0, |metadata| metadata.len());
        let _ = sender.send(ModelDownloadEvent {
            category,
            state: ModelDownloadState::Downloading {
                bytes: completed.saturating_add(partial_size),
                total,
            },
        });
        std::thread::sleep(Duration::from_millis(200));
    }
    let output = child
        .wait_with_output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "download failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    if sha256_file(&partial)? != artifact.sha256 {
        let _ = std::fs::remove_file(&partial);
        return Err(format!("checksum mismatch: {}", artifact.relative_path));
    }
    if destination.exists() {
        std::fs::remove_file(&destination).map_err(|error| error.to_string())?;
    }
    std::fs::rename(&partial, &destination).map_err(|error| error.to_string())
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
    }
}
