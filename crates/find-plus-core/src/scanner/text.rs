use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use crate::formats::{FormatFamily, FormatInfo};
use crate::model::{DocumentId, DocumentPage, ExtractedDocument, PageSource, ViewerKind};

use super::{ScanError, Scanner};

#[derive(Debug, Default)]
pub struct TextScanner;

impl Scanner for TextScanner {
    fn name(&self) -> &'static str {
        "text"
    }

    fn supports(&self, info: FormatInfo) -> bool {
        info.family == FormatFamily::Text
    }

    fn extract(
        &self,
        path: &Path,
        relative_path: &Path,
        max_file_bytes: u64,
        _cancelled: &Arc<AtomicBool>,
    ) -> Result<Option<ExtractedDocument>, ScanError> {
        let metadata = std::fs::metadata(path).map_err(|error| ScanError::io(path, error))?;
        if metadata.len() > max_file_bytes {
            return Err(ScanError::too_large(path));
        }

        let bytes = std::fs::read(path).map_err(|error| ScanError::io(path, error))?;
        if bytes.iter().take(8 * 1024).any(|byte| *byte == 0) {
            return Ok(None);
        }
        let text = String::from_utf8(bytes).map_err(|_| ScanError::encoding(path))?;

        Ok(Some(ExtractedDocument {
            document_id: DocumentId::from_relative_path(relative_path),
            path: path.to_path_buf(),
            relative_path: relative_path.to_path_buf(),
            viewer: ViewerKind::Text,
            pages: vec![DocumentPage {
                page_number: 1,
                width: 0.0,
                height: 0.0,
                text,
                source: PageSource::TextLayer,
                table: None,
            }],
            outline: Vec::new(),
            media_segments: Vec::new(),
        }))
    }
}
