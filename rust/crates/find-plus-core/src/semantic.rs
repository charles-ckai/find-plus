//! Optional local SigLIP image and text embeddings.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use image::imageops::FilterType;
use ort::session::Session;
use thiserror::Error;
use tokenizers::Tokenizer;

const IMAGE_SIZE: u32 = 224;
static ENVIRONMENT: OnceLock<Result<ort::environment::Environment, String>> = OnceLock::new();

#[derive(Debug, Error)]
pub enum SemanticError {
    #[error("semantic runtime is not configured: {0}")]
    NotConfigured(&'static str),
    #[error("could not initialize ONNX Runtime: {0}")]
    Runtime(String),
    #[error("could not load semantic model: {0}")]
    Model(String),
    #[error("could not load tokenizer: {0}")]
    Tokenizer(String),
    #[error("could not read image: {0}")]
    Image(String),
    #[error("semantic inference failed: {0}")]
    Inference(String),
    #[error("semantic model returned an invalid embedding")]
    InvalidEmbedding,
}

/// Loaded SigLIP vision and text sessions.
pub struct SemanticModels {
    vision: Session,
    text: Session,
    tokenizer: Tokenizer,
}

impl SemanticModels {
    /// Loads sessions from the `FIND_PLUS_*` runtime environment.
    pub fn from_environment() -> Result<Self, SemanticError> {
        let runtime = required_path("FIND_PLUS_ONNX_RUNTIME")?;
        let vision =
            required_model_path("FIND_PLUS_VISUAL_MODEL", "siglip2/vision_model_int8.onnx")?;
        let text = required_model_path(
            "FIND_PLUS_VISUAL_TEXT_MODEL",
            "siglip2/text_model_int8.onnx",
        )?;
        let tokenizer = std::env::var_os("FIND_PLUS_SIGLIP_DIR")
            .map(PathBuf::from)
            .map(|path| path.join("tokenizer.json"))
            .filter(|path| path.is_file())
            .unwrap_or_else(|| crate::model_data_dir().join("siglip2/tokenizer.json"));
        Self::load(&runtime, &vision, &text, &tokenizer)
    }

    /// Loads semantic sessions from explicit local paths.
    pub fn load(
        runtime: &Path,
        vision_model: &Path,
        text_model: &Path,
        tokenizer: &Path,
    ) -> Result<Self, SemanticError> {
        let environment = ENVIRONMENT
            .get_or_init(|| {
                ort::init_from(runtime)
                    .map_err(|error| error.to_string())?
                    .with_name("find-plus-semantic")
                    .build()
                    .map_err(|error| error.to_string())
            })
            .as_ref()
            .map_err(|error| SemanticError::Runtime(error.clone()))?;
        let vision = Session::builder(environment)
            .map_err(|error| SemanticError::Model(error.to_string()))?
            .with_intra_threads(1)
            .map_err(|error| SemanticError::Model(error.to_string()))?
            .commit_from_file(vision_model)
            .map_err(|error| SemanticError::Model(error.to_string()))?;
        let text = Session::builder(environment)
            .map_err(|error| SemanticError::Model(error.to_string()))?
            .with_intra_threads(1)
            .map_err(|error| SemanticError::Model(error.to_string()))?
            .commit_from_file(text_model)
            .map_err(|error| SemanticError::Model(error.to_string()))?;
        let tokenizer = Tokenizer::from_file(tokenizer)
            .map_err(|error| SemanticError::Tokenizer(error.to_string()))?;
        Ok(Self {
            vision,
            text,
            tokenizer,
        })
    }

    pub fn embed_text(&mut self, text: &str) -> Result<Vec<f32>, SemanticError> {
        let encoding = self
            .tokenizer
            .encode(text, true)
            .map_err(|error| SemanticError::Tokenizer(error.to_string()))?;
        let ids: Vec<i64> = encoding.get_ids().iter().map(|id| i64::from(*id)).collect();
        let input =
            ort::value::Tensor::from_array((vec![1_i64, encoding.get_ids().len() as i64], ids))
                .map_err(|error| SemanticError::Inference(error.to_string()))?;
        let outputs = self
            .text
            .run(ort::inputs!["input_ids" => input])
            .map_err(|error| SemanticError::Inference(error.to_string()))?;
        embedding_from_outputs(&outputs)
    }

    pub fn embed_image(&mut self, path: &Path) -> Result<Vec<f32>, SemanticError> {
        let pixels = preprocess_image(path)?;
        let input = ort::value::Tensor::from_array((
            vec![1_i64, 3, i64::from(IMAGE_SIZE), i64::from(IMAGE_SIZE)],
            pixels,
        ))
        .map_err(|error| SemanticError::Inference(error.to_string()))?;
        let outputs = self
            .vision
            .run(ort::inputs!["pixel_values" => input])
            .map_err(|error| SemanticError::Inference(error.to_string()))?;
        embedding_from_outputs(&outputs)
    }
}

fn required_path(environment: &'static str) -> Result<PathBuf, SemanticError> {
    let path = std::env::var_os(environment)
        .map(PathBuf::from)
        .ok_or(SemanticError::NotConfigured(environment))?;
    if !path.is_file() {
        return Err(SemanticError::NotConfigured(environment));
    }
    Ok(path)
}

fn required_model_path(
    environment: &'static str,
    relative_path: &str,
) -> Result<PathBuf, SemanticError> {
    let configured = std::env::var_os(environment).map(PathBuf::from);
    let path = configured
        .filter(|path| path.is_file())
        .unwrap_or_else(|| crate::model_data_dir().join(relative_path));
    if !path.is_file() {
        return Err(SemanticError::NotConfigured(environment));
    }
    Ok(path)
}

fn preprocess_image(path: &Path) -> Result<Vec<f32>, SemanticError> {
    let image = image::ImageReader::open(path)
        .map_err(|error| SemanticError::Image(error.to_string()))?
        .with_guessed_format()
        .map_err(|error| SemanticError::Image(error.to_string()))?
        .decode()
        .map_err(|error| SemanticError::Image(error.to_string()))?
        .resize_exact(IMAGE_SIZE, IMAGE_SIZE, FilterType::CatmullRom)
        .to_rgb8();
    let plane = usize::try_from(IMAGE_SIZE * IMAGE_SIZE).unwrap_or_default();
    let mut output = vec![0.0_f32; plane * 3];
    for (index, pixel) in image.pixels().enumerate() {
        for channel in 0..3 {
            output[channel * plane + index] = f32::from(pixel[channel]) / 127.5 - 1.0;
        }
    }
    Ok(output)
}

fn embedding_from_outputs(
    outputs: &ort::session::SessionOutputs<'_>,
) -> Result<Vec<f32>, SemanticError> {
    let output = outputs
        .get("pooler_output")
        .or_else(|| outputs.get("image_embeds"))
        .or_else(|| outputs.get("text_embeds"))
        .or_else(|| outputs.get("last_hidden_state"))
        .ok_or(SemanticError::InvalidEmbedding)?;
    let (_, values) = output
        .try_extract_tensor::<f32>()
        .map_err(|error| SemanticError::Inference(error.to_string()))?;
    let mut embedding = values.to_vec();
    let norm = embedding
        .iter()
        .map(|value| value * value)
        .sum::<f32>()
        .sqrt();
    if !norm.is_finite() || norm <= f32::EPSILON {
        return Err(SemanticError::InvalidEmbedding);
    }
    for value in &mut embedding {
        *value /= norm;
    }
    Ok(embedding)
}

/// Cosine similarity for two normalized embeddings.
pub fn cosine_similarity(left: &[f32], right: &[f32]) -> f32 {
    left.iter()
        .zip(right)
        .map(|(left, right)| left * right)
        .sum::<f32>()
        .clamp(-1.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn siglip_sessions_load_from_the_configured_runtime() {
        if std::env::var_os("FIND_PLUS_ONNX_RUNTIME").is_none() {
            return;
        }
        let mut models = SemanticModels::from_environment().expect("load semantic models");
        let text = models.embed_text("a dog").expect("embed text");
        assert!(text.len() >= 512);
        assert!(text.iter().all(|value| value.is_finite()));
    }

    #[test]
    fn dog_text_embedding_is_closer_to_the_dog_image_than_to_blue() {
        let Some(dog_path) = std::env::var_os("FIND_PLUS_DOG_IMAGE").map(PathBuf::from) else {
            return;
        };
        let directory = tempfile::tempdir().expect("semantic fixture");
        let blue_path = directory.path().join("blue.png");
        image::RgbImage::from_pixel(224, 224, image::Rgb([20, 40, 220]))
            .save(&blue_path)
            .expect("blue image");

        let mut models = SemanticModels::from_environment().expect("load semantic models");
        let query = models.embed_text("狗").expect("text embedding");
        let cat_query = models.embed_text("猫").expect("cat text embedding");
        let car_query = models.embed_text("汽车").expect("car text embedding");
        let dog = models.embed_image(&dog_path).expect("dog embedding");
        let blue = models.embed_image(&blue_path).expect("blue embedding");
        let dog_score = cosine_similarity(&query, &dog);
        let blue_score = cosine_similarity(&query, &blue);
        let cat_score = cosine_similarity(&cat_query, &dog);
        let car_score = cosine_similarity(&car_query, &dog);
        eprintln!("dog={dog_score:.4} blue={blue_score:.4} cat={cat_score:.4} car={car_score:.4}");
        assert!(
            dog_score > blue_score,
            "dog score {dog_score} should exceed blue score {blue_score}"
        );
    }
}
