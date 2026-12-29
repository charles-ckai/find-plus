//! Persistent Tantivy index with an on-disk workspace manifest.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;

use ignore::{DirEntry, WalkBuilder};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tantivy::collector::TopDocs;
use tantivy::query::{AllQuery, Query, QueryParser};
use tantivy::schema::{
    Field, IndexRecordOption, STORED, STRING, Schema, TantivyDocument, TextFieldIndexing,
    TextOptions, Value,
};
use tantivy::tokenizer::{AsciiFoldingFilter, LowerCaser, NgramTokenizer, TextAnalyzer};
use tantivy::{Index, IndexReader, IndexWriter, ReloadPolicy, Term};
use thiserror::Error;

use crate::formats::FormatRegistry;
use crate::model::{
    DocumentPage, ExtractedDocument, FileMatch, MediaSegment, SearchQuery, ViewerKind,
};
use crate::privacy::SensitiveFilePolicy;
use crate::query::CompiledQuery;
use crate::scanner::{ScanError, ScannerRegistry, match_document};

const INDEX_SCHEMA_VERSION: u64 = 2;
const EXTRACTOR_VERSION: u64 = 2;
const WRITER_MEMORY_BYTES: usize = 50_000_000;

/// Index failures surfaced to the application.
#[derive(Debug, Error)]
pub enum IndexError {
    #[error("index I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("Tantivy failed: {0}")]
    Tantivy(#[from] tantivy::TantivyError),
    #[error("index query failed: {0}")]
    Query(#[from] tantivy::query::QueryParserError),
    #[error("index metadata is invalid: {0}")]
    Metadata(#[from] serde_json::Error),
    #[error("index schema is incompatible; rebuild the index")]
    IncompatibleSchema,
    #[error("could not extract {path}: {source}")]
    Extract {
        path: String,
        #[source]
        source: ScanError,
    },
    #[error("could not persist index manifest: {0}")]
    Manifest(String),
    #[error("index rebuild is required: {0}")]
    RebuildRequired(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct FileStamp {
    size: u64,
    modified_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct IndexManifest {
    schema_version: u64,
    extractor_version: u64,
    extraction_signature: String,
    revision: u64,
    documents: BTreeMap<String, FileStamp>,
}

impl Default for IndexManifest {
    fn default() -> Self {
        Self {
            schema_version: INDEX_SCHEMA_VERSION,
            extractor_version: EXTRACTOR_VERSION,
            extraction_signature: String::new(),
            revision: 0,
            documents: BTreeMap::new(),
        }
    }
}

/// Report returned after an incremental index pass.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncReport {
    pub scanned: u64,
    pub indexed: u64,
    pub removed: u64,
    pub skipped_sensitive: u64,
    pub warnings: Vec<String>,
}

/// User-visible index metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexStats {
    pub revision: u64,
    pub documents: u64,
    pub index_bytes: u64,
    pub extractor_version: u64,
}

#[derive(Debug, Clone, Copy)]
struct IndexFields {
    document_id: Field,
    path: Field,
    relative_path: Field,
    viewer: Field,
    extension: Field,
    body: Field,
    pages_json: Field,
    segments_json: Field,
    content_hash: Field,
    modified_ms: Field,
    size: Field,
    extractor_version: Field,
}

/// An opened persistent index. Mutating methods are intentionally `&mut self`.
pub struct WorkspaceIndex {
    base_path: PathBuf,
    index: Index,
    reader: IndexReader,
    writer: IndexWriter,
    fields: IndexFields,
    manifest: IndexManifest,
    scanners: ScannerRegistry,
    privacy: SensitiveFilePolicy,
}

impl WorkspaceIndex {
    /// Opens or creates a workspace index.
    pub fn open_or_create(
        base_path: impl AsRef<Path>,
        scanners: ScannerRegistry,
    ) -> Result<Self, IndexError> {
        Self::open_or_create_with_privacy(base_path, scanners, SensitiveFilePolicy::default())
    }

    pub fn open_or_create_with_privacy(
        base_path: impl AsRef<Path>,
        scanners: ScannerRegistry,
        privacy: SensitiveFilePolicy,
    ) -> Result<Self, IndexError> {
        let base_path = base_path.as_ref().to_path_buf();
        std::fs::create_dir_all(&base_path)?;
        let manifest_path = manifest_path(&base_path);
        let manifest_exists = manifest_path.is_file();
        let mut manifest = load_manifest(&manifest_path)?;
        if manifest.schema_version != INDEX_SCHEMA_VERSION
            || manifest.extractor_version != EXTRACTOR_VERSION
        {
            return Err(IndexError::RebuildRequired(format!(
                "schema {}, extractor {}",
                manifest.schema_version, manifest.extractor_version
            )));
        }
        let extraction_signature = scanners.extraction_signature().to_owned();
        if manifest_exists && manifest.extraction_signature != extraction_signature {
            return Err(IndexError::RebuildRequired(
                "OCR or speech recognition settings changed".to_owned(),
            ));
        }
        if !manifest_exists {
            manifest.extraction_signature = extraction_signature;
        }

        let index_path = base_path.join("text-index");
        let schema = build_schema();
        let (index, reader) = if index_path.join("meta.json").exists() {
            let index = Index::open_in_dir(&index_path)?;
            let reader = index
                .reader_builder()
                .reload_policy(ReloadPolicy::Manual)
                .try_into()?;
            (index, reader)
        } else {
            std::fs::create_dir_all(&index_path)?;
            let index = Index::create_in_dir(&index_path, schema.clone())?;
            let reader = index
                .reader_builder()
                .reload_policy(ReloadPolicy::Manual)
                .try_into()?;
            (index, reader)
        };
        register_tokenizers(&index)?;
        let fields = fields_from_schema(&index.schema())?;
        let writer = index.writer(WRITER_MEMORY_BYTES)?;

        Ok(Self {
            base_path,
            index,
            reader,
            writer,
            fields,
            manifest,
            scanners,
            privacy,
        })
    }

    /// Opens an index, preserving and replacing it when recovery is required.
    pub fn open_or_recover_with_privacy(
        base_path: impl AsRef<Path>,
        scanners: ScannerRegistry,
        privacy: SensitiveFilePolicy,
    ) -> Result<Self, IndexError> {
        let base_path = base_path.as_ref().to_path_buf();
        match Self::open_or_create_with_privacy(&base_path, scanners.clone(), privacy.clone()) {
            Ok(index) => Ok(index),
            Err(first_error) => {
                if base_path.exists() {
                    let suffix = std::time::SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map_or(0, |duration| duration.as_secs());
                    let backup = base_path.with_extension(format!("rebuild-{suffix}"));
                    std::fs::rename(&base_path, &backup).map_err(|error| {
                        IndexError::RebuildRequired(format!(
                            "{first_error}; could not preserve broken index at {}: {error}",
                            backup.display()
                        ))
                    })?;
                }
                Self::open_or_create_with_privacy(base_path, scanners, privacy)
            }
        }
    }

    /// Incrementally updates the index from filesystem metadata.
    pub fn sync(
        &mut self,
        root: &Path,
        max_file_bytes: u64,
        cancelled: &Arc<AtomicBool>,
    ) -> Result<SyncReport, IndexError> {
        let mut report = SyncReport::default();
        let mut seen = BTreeSet::new();
        let mut changed = Vec::new();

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
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    report.warnings.push(error.to_string());
                    continue;
                }
            };
            if !is_regular_file(&entry) {
                continue;
            }
            let path = entry.path();
            if !FormatRegistry.supports(path) {
                continue;
            }
            if !self.privacy.persists(path) {
                report.skipped_sensitive += 1;
                continue;
            }
            let relative_path = match path.strip_prefix(root) {
                Ok(relative_path) => relative_path,
                Err(error) => {
                    report.warnings.push(error.to_string());
                    continue;
                }
            };
            let stamp = match file_stamp(path) {
                Ok(stamp) => stamp,
                Err(error) => {
                    report.warnings.push(format!("{}: {error}", path.display()));
                    continue;
                }
            };
            if stamp.size > max_file_bytes {
                report.warnings.push(format!(
                    "{} exceeds the configured file size limit",
                    relative_path.display()
                ));
                continue;
            }

            report.scanned += 1;
            let key = relative_key(relative_path);
            seen.insert(key.clone());
            if self.manifest.documents.get(&key) != Some(&stamp) {
                changed.push((path.to_path_buf(), relative_path.to_path_buf(), stamp));
            }
        }

        let removed = self
            .manifest
            .documents
            .keys()
            .filter(|key| !seen.contains(*key))
            .cloned()
            .collect::<Vec<_>>();
        for key in &removed {
            self.writer
                .delete_term(Term::from_field_text(self.fields.document_id, key));
        }

        for (path, relative_path, stamp) in changed {
            if cancelled.load(Ordering::Relaxed) {
                break;
            }
            let document =
                match self
                    .scanners
                    .extract(&path, &relative_path, stamp.size.max(1), cancelled)
                {
                    Ok(Some(document)) => document,
                    Ok(None) => continue,
                    Err(source) => {
                        report
                            .warnings
                            .push(format!("{}: {source}", path.display()));
                        continue;
                    }
                };

            let key = relative_key(&relative_path);
            self.writer
                .delete_term(Term::from_field_text(self.fields.document_id, &key));
            self.writer.add_document(index_document(
                self.fields,
                &key,
                stamp,
                &document,
                &path,
            )?)?;
            self.manifest.documents.insert(key, stamp);
            report.indexed += 1;
        }

        if report.indexed > 0 || !removed.is_empty() {
            self.writer.commit()?;
            self.reader.reload()?;
            self.manifest.revision = self.manifest.revision.saturating_add(1);
            write_manifest(&manifest_path(&self.base_path), &self.manifest)?;
        }
        report.removed = removed.len() as u64;
        Ok(report)
    }

    /// Deletes all indexed content and resets the revision manifest.
    pub fn clear(&mut self) -> Result<(), IndexError> {
        self.writer.delete_all_documents()?;
        self.writer.commit()?;
        self.reader.reload()?;
        self.manifest = IndexManifest {
            extraction_signature: self.scanners.extraction_signature().to_owned(),
            revision: self.manifest.revision.saturating_add(1),
            ..IndexManifest::default()
        };
        write_manifest(&manifest_path(&self.base_path), &self.manifest)?;
        Ok(())
    }

    /// Searches committed documents and applies exact query semantics in Rust.
    pub fn search(&self, query: &SearchQuery, limit: usize) -> Result<Vec<FileMatch>, IndexError> {
        let compiled = CompiledQuery::compile(query.clone()).map_err(|error| {
            IndexError::RebuildRequired(format!("query could not be compiled: {error}"))
        })?;
        let searcher = self.reader.searcher();
        if searcher.num_docs() == 0 {
            return Ok(Vec::new());
        }

        let parser = QueryParser::for_index(&self.index, vec![self.fields.body]);
        let parsed_recall = compiled.recall_expression().and_then(|expression| {
            if expression.trim().is_empty() {
                None
            } else {
                parser.parse_query(&expression).ok()
            }
        });
        let recall_limit = if parsed_recall.is_some() {
            limit
                .max(1)
                .saturating_mul(8)
                .max(100)
                .min(searcher.num_docs() as usize)
        } else {
            searcher.num_docs() as usize
        };
        let recall_query: Box<dyn Query> = parsed_recall.unwrap_or_else(|| Box::new(AllQuery));
        let top_documents = searcher.search(
            recall_query.as_ref(),
            &TopDocs::with_limit(recall_limit).order_by_score(),
        )?;

        let mut files = Vec::new();
        for (_score, address) in top_documents {
            let stored: TantivyDocument = searcher.doc(address)?;
            let Some(document) = stored_document(&stored, self.fields) else {
                continue;
            };
            if !compiled.allows_path(&document.relative_path) {
                continue;
            }
            if !compiled.allows_viewer(document.viewer) {
                continue;
            }
            if let Some(file_match) = match_document(&document, &compiled) {
                files.push(file_match);
                if files.len() >= limit {
                    break;
                }
            }
        }
        Ok(files)
    }

    /// Returns committed document count and current revision.
    pub fn stats(&self) -> Result<IndexStats, IndexError> {
        Ok(IndexStats {
            revision: self.manifest.revision,
            documents: self.reader.searcher().num_docs(),
            index_bytes: directory_size(&self.base_path)?,
            extractor_version: self.manifest.extractor_version,
        })
    }

    pub fn base_path(&self) -> &Path {
        &self.base_path
    }
}

fn build_schema() -> Schema {
    let ngram = TextOptions::default().set_indexing_options(
        TextFieldIndexing::default()
            .set_tokenizer("find_plus_ngram")
            .set_index_option(IndexRecordOption::WithFreqsAndPositions),
    );
    let mut builder = Schema::builder();
    builder.add_text_field("document_id", STRING | STORED);
    builder.add_text_field("path", STRING | STORED);
    builder.add_text_field("relative_path", STRING | STORED);
    builder.add_text_field("viewer", STRING | STORED);
    builder.add_text_field("extension", STRING | STORED);
    builder.add_text_field("body", ngram);
    builder.add_text_field("pages_json", STORED);
    builder.add_text_field("segments_json", STORED);
    builder.add_text_field("content_hash", STRING | STORED);
    builder.add_u64_field("modified_ms", STORED);
    builder.add_u64_field("size", STORED);
    builder.add_u64_field("extractor_version", STORED);
    builder.build()
}

fn fields_from_schema(schema: &Schema) -> Result<IndexFields, IndexError> {
    Ok(IndexFields {
        document_id: schema
            .get_field("document_id")
            .map_err(|_| IndexError::IncompatibleSchema)?,
        path: schema
            .get_field("path")
            .map_err(|_| IndexError::IncompatibleSchema)?,
        relative_path: schema
            .get_field("relative_path")
            .map_err(|_| IndexError::IncompatibleSchema)?,
        viewer: schema
            .get_field("viewer")
            .map_err(|_| IndexError::IncompatibleSchema)?,
        extension: schema
            .get_field("extension")
            .map_err(|_| IndexError::IncompatibleSchema)?,
        body: schema
            .get_field("body")
            .map_err(|_| IndexError::IncompatibleSchema)?,
        pages_json: schema
            .get_field("pages_json")
            .map_err(|_| IndexError::IncompatibleSchema)?,
        segments_json: schema
            .get_field("segments_json")
            .map_err(|_| IndexError::IncompatibleSchema)?,
        content_hash: schema
            .get_field("content_hash")
            .map_err(|_| IndexError::IncompatibleSchema)?,
        modified_ms: schema
            .get_field("modified_ms")
            .map_err(|_| IndexError::IncompatibleSchema)?,
        size: schema
            .get_field("size")
            .map_err(|_| IndexError::IncompatibleSchema)?,
        extractor_version: schema
            .get_field("extractor_version")
            .map_err(|_| IndexError::IncompatibleSchema)?,
    })
}

fn register_tokenizers(index: &Index) -> Result<(), IndexError> {
    let tokenizer = TextAnalyzer::builder(
        NgramTokenizer::new(2, 3, false)
            .map_err(|error| IndexError::RebuildRequired(error.to_string()))?,
    )
    .filter(LowerCaser)
    .filter(AsciiFoldingFilter)
    .build();
    index.tokenizers().register("find_plus_ngram", tokenizer);
    Ok(())
}

fn index_document(
    fields: IndexFields,
    key: &str,
    stamp: FileStamp,
    document: &ExtractedDocument,
    source_path: &Path,
) -> Result<TantivyDocument, IndexError> {
    let mut output = TantivyDocument::new();
    let pages_json = serde_json::to_string(&document.pages)?;
    let segments_json = serde_json::to_string(&document.media_segments)?;
    let body = document
        .pages
        .iter()
        .map(|page| page.text.as_str())
        .chain(
            document
                .media_segments
                .iter()
                .map(|segment| segment.text.as_str()),
        )
        .collect::<Vec<_>>()
        .join("\n");
    let content_hash = sha256_file(source_path)?;

    output.add_text(fields.document_id, key);
    output.add_text(fields.path, document.path.to_string_lossy());
    output.add_text(
        fields.relative_path,
        document.relative_path.to_string_lossy(),
    );
    output.add_text(fields.viewer, viewer_name(document.viewer));
    output.add_text(
        fields.extension,
        source_path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase(),
    );
    output.add_text(fields.body, body);
    output.add_text(fields.pages_json, pages_json);
    output.add_text(fields.segments_json, segments_json);
    output.add_text(fields.content_hash, content_hash);
    output.add_u64(fields.modified_ms, stamp.modified_ms);
    output.add_u64(fields.size, stamp.size);
    output.add_u64(fields.extractor_version, EXTRACTOR_VERSION);
    Ok(output)
}

fn stored_document(stored: &TantivyDocument, fields: IndexFields) -> Option<ExtractedDocument> {
    let document_id = text_value(stored, fields.document_id)?;
    let path = PathBuf::from(text_value(stored, fields.path)?);
    let relative_path = PathBuf::from(text_value(stored, fields.relative_path)?);
    let viewer = viewer_from_name(&text_value(stored, fields.viewer)?)?;
    let pages: Vec<DocumentPage> =
        serde_json::from_str(&text_value(stored, fields.pages_json)?).ok()?;
    let media_segments: Vec<MediaSegment> =
        serde_json::from_str(&text_value(stored, fields.segments_json)?).ok()?;
    Some(ExtractedDocument {
        document_id: crate::model::DocumentId::new(document_id),
        path,
        relative_path,
        viewer,
        pages,
        outline: Vec::new(),
        media_segments,
    })
}

fn text_value(document: &TantivyDocument, field: Field) -> Option<String> {
    document
        .get_first(field)
        .and_then(|value| value.as_str())
        .map(str::to_owned)
}

fn viewer_name(viewer: ViewerKind) -> &'static str {
    match viewer {
        ViewerKind::Text => "text",
        ViewerKind::Pdf => "pdf",
        ViewerKind::Office => "office",
        ViewerKind::Table => "table",
        ViewerKind::Image => "image",
        ViewerKind::Audio => "audio",
        ViewerKind::Video => "video",
        ViewerKind::Unsupported => "unsupported",
    }
}

fn viewer_from_name(value: &str) -> Option<ViewerKind> {
    match value {
        "text" => Some(ViewerKind::Text),
        "pdf" => Some(ViewerKind::Pdf),
        "office" => Some(ViewerKind::Office),
        "table" => Some(ViewerKind::Table),
        "image" => Some(ViewerKind::Image),
        "audio" => Some(ViewerKind::Audio),
        "video" => Some(ViewerKind::Video),
        "unsupported" => Some(ViewerKind::Unsupported),
        _ => None,
    }
}

fn is_regular_file(entry: &DirEntry) -> bool {
    entry
        .file_type()
        .is_some_and(|file_type| file_type.is_file())
}

fn file_stamp(path: &Path) -> std::io::Result<FileStamp> {
    let metadata = std::fs::metadata(path)?;
    let modified_ms = metadata
        .modified()
        .ok()
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        });
    Ok(FileStamp {
        size: metadata.len(),
        modified_ms,
    })
}

fn relative_key(relative_path: &Path) -> String {
    relative_path.to_string_lossy().replace('\\', "/")
}

fn sha256_file(path: &Path) -> Result<String, IndexError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize();
    let mut output = String::with_capacity(digest.len() * 2);
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for byte in digest {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    Ok(output)
}

fn manifest_path(base_path: &Path) -> PathBuf {
    base_path.join("manifest.json")
}

/// Stable per-workspace index directory under the application data root.
pub fn workspace_index_path(data_root: &Path, workspace_root: &Path) -> PathBuf {
    let mut hasher = Sha256::new();
    hasher.update(workspace_root.to_string_lossy().as_bytes());
    let digest = hasher.finalize();
    let workspace_hash = digest
        .iter()
        .take(12)
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    data_root.join("workspaces").join(workspace_hash)
}

fn load_manifest(path: &Path) -> Result<IndexManifest, IndexError> {
    if !path.exists() {
        return Ok(IndexManifest::default());
    }
    let bytes = std::fs::read(path)?;
    Ok(serde_json::from_slice(&bytes)?)
}

fn write_manifest(path: &Path, manifest: &IndexManifest) -> Result<(), IndexError> {
    let parent = path
        .parent()
        .ok_or_else(|| IndexError::Manifest("manifest has no parent directory".to_owned()))?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)
        .map_err(|error| IndexError::Manifest(error.to_string()))?;
    let bytes = serde_json::to_vec_pretty(manifest)?;
    temporary
        .write_all(&bytes)
        .map_err(|error| IndexError::Manifest(error.to_string()))?;
    temporary
        .as_file()
        .sync_all()
        .map_err(|error| IndexError::Manifest(error.to_string()))?;
    temporary
        .persist(path)
        .map_err(|error| IndexError::Manifest(error.to_string()))?;
    Ok(())
}

fn directory_size(path: &Path) -> Result<u64, IndexError> {
    if !path.exists() {
        return Ok(0);
    }
    let mut bytes = 0_u64;
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        let metadata = entry.metadata()?;
        bytes = bytes.saturating_add(if metadata.is_dir() {
            directory_size(&entry.path())?
        } else {
            metadata.len()
        });
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::atomic::AtomicBool;

    use tempfile::tempdir;

    use super::*;

    fn sync_index(index: &mut WorkspaceIndex, root: &Path) -> SyncReport {
        index
            .sync(root, 16 * 1024 * 1024, &Arc::new(AtomicBool::new(false)))
            .expect("index sync")
    }

    #[test]
    fn index_survives_reopen_and_finds_persisted_text() {
        let workspace = tempdir().expect("workspace");
        let data = tempdir().expect("data");
        fs::write(workspace.path().join("notes.txt"), "first\nneedle\n").expect("write");
        {
            let mut index = WorkspaceIndex::open_or_create(
                data.path(),
                ScannerRegistry::with_default_scanners(),
            )
            .expect("open");
            sync_index(&mut index, workspace.path());
        }

        let index =
            WorkspaceIndex::open_or_create(data.path(), ScannerRegistry::with_default_scanners())
                .expect("reopen");
        let results = index
            .search(
                &SearchQuery::new(workspace.path().to_path_buf(), "needle"),
                20,
            )
            .expect("search");

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].relative_path, PathBuf::from("notes.txt"));
        assert_eq!(results[0].matches[0].line_number, 2);
    }

    #[test]
    fn incremental_sync_replaces_modified_content_and_removes_deleted_files() {
        let workspace = tempdir().expect("workspace");
        let data = tempdir().expect("data");
        let note_path = workspace.path().join("notes.txt");
        fs::write(&note_path, "oldword\n").expect("write old");
        let mut index =
            WorkspaceIndex::open_or_create(data.path(), ScannerRegistry::with_default_scanners())
                .expect("open");
        sync_index(&mut index, workspace.path());

        fs::write(&note_path, "newword\n").expect("write new");
        sync_index(&mut index, workspace.path());
        let old_results = index
            .search(
                &SearchQuery::new(workspace.path().to_path_buf(), "oldword"),
                20,
            )
            .expect("search old");
        let new_results = index
            .search(
                &SearchQuery::new(workspace.path().to_path_buf(), "newword"),
                20,
            )
            .expect("search new");

        assert!(old_results.is_empty());
        assert_eq!(new_results.len(), 1);

        fs::remove_file(note_path).expect("delete file");
        sync_index(&mut index, workspace.path());
        let deleted_results = index
            .search(
                &SearchQuery::new(workspace.path().to_path_buf(), "newword"),
                20,
            )
            .expect("search deleted");
        assert!(deleted_results.is_empty());
    }

    #[test]
    fn sensitive_files_are_not_persisted_or_searchable() {
        let workspace = tempdir().expect("workspace");
        let data = tempdir().expect("data");
        fs::write(workspace.path().join(".env"), "SECRET=needle\n").expect("write secret");
        let mut index =
            WorkspaceIndex::open_or_create(data.path(), ScannerRegistry::with_default_scanners())
                .expect("open");

        let report = sync_index(&mut index, workspace.path());
        let results = index
            .search(
                &SearchQuery::new(workspace.path().to_path_buf(), "needle"),
                20,
            )
            .expect("search");

        assert_eq!(report.skipped_sensitive, 1);
        assert!(results.is_empty());
    }

    #[test]
    fn indexed_search_applies_include_and_exclude_rules() {
        let workspace = tempdir().expect("workspace");
        let data = tempdir().expect("data");
        fs::create_dir(workspace.path().join("src")).expect("src directory");
        fs::write(workspace.path().join("main.rs"), "needle\n").expect("write main");
        fs::write(workspace.path().join("src/lib.rs"), "needle\n").expect("write lib");
        fs::write(workspace.path().join("notes.txt"), "needle\n").expect("write notes");
        let mut index =
            WorkspaceIndex::open_or_create(data.path(), ScannerRegistry::with_default_scanners())
                .expect("open");
        sync_index(&mut index, workspace.path());

        let results = index
            .search(
                &SearchQuery::new(workspace.path().to_path_buf(), "needle")
                    .with_include(Some("*.rs".into()))
                    .with_exclude(Some("src/**".into())),
                20,
            )
            .expect("search");

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].relative_path, PathBuf::from("main.rs"));
    }

    #[test]
    fn indexed_search_matches_supported_cjk_and_accented_text() {
        let workspace = tempdir().expect("workspace");
        let data = tempdir().expect("data");
        fs::write(
            workspace.path().join("languages.txt"),
            "简体中文关键词\n繁體中文關鍵詞\n日本語の検索\nbúsqueda española\n",
        )
        .expect("write multilingual text");
        let mut index =
            WorkspaceIndex::open_or_create(data.path(), ScannerRegistry::with_default_scanners())
                .expect("open");
        sync_index(&mut index, workspace.path());

        for query in [
            "中文关键词",
            "中文關鍵詞",
            "日本語",
            "española",
            "ESPAÑOLA",
            "espanola",
            "ESPANOLA",
        ] {
            let results = index
                .search(&SearchQuery::new(workspace.path().to_path_buf(), query), 20)
                .unwrap_or_else(|error| panic!("search {query}: {error}"));
            assert_eq!(results.len(), 1, "query {query} should find the file");
        }
    }

    #[test]
    fn indexed_tokenized_search_matches_segmented_words_in_all_supported_languages() {
        let workspace = tempdir().expect("workspace");
        let data = tempdir().expect("data");
        fs::write(
            workspace.path().join("languages.txt"),
            "这里讨论中文，并且提供分词搜索能力\n\
             繁體中文關鍵詞，也提供搜尋與功能\n\
             日本語の検索機能\n\
             local full text search\n\
             la búsqueda rápida y española\n",
        )
        .expect("write multilingual text");
        let mut index =
            WorkspaceIndex::open_or_create(data.path(), ScannerRegistry::with_default_scanners())
                .expect("open");
        sync_index(&mut index, workspace.path());

        for query in [
            "中文分词",
            "繁體搜尋",
            "繁體中文關鍵詞",
            "繁",
            "日本語検索",
            "full search",
            "busqueda rapida",
        ] {
            let results = index
                .search(
                    &SearchQuery::new(workspace.path().to_path_buf(), query)
                        .with_mode(crate::MatchMode::Tokenized),
                    20,
                )
                .unwrap_or_else(|error| panic!("tokenized search {query}: {error}"));
            assert_eq!(results.len(), 1, "query {query} should find the file");
        }
    }

    #[test]
    fn changing_recognition_language_requires_index_rebuild() {
        let workspace = tempdir().expect("workspace");
        let data = tempdir().expect("data");
        fs::write(workspace.path().join("notes.txt"), "needle\n").expect("write");
        let original = ScannerRegistry::with_recognition_options(
            None,
            Some("chi_sim+eng".to_owned()),
            true,
            false,
            crate::SpeechLanguage::Auto,
        );
        {
            let mut index = WorkspaceIndex::open_or_create(data.path(), original)
                .expect("create multilingual index");
            sync_index(&mut index, workspace.path());
        }

        let changed = ScannerRegistry::with_recognition_options(
            None,
            Some("jpn+eng".to_owned()),
            true,
            false,
            crate::SpeechLanguage::Japanese,
        );
        let error = match WorkspaceIndex::open_or_create(data.path(), changed) {
            Ok(_) => panic!("changed recognition settings must invalidate the index"),
            Err(error) => error,
        };

        assert!(matches!(error, IndexError::RebuildRequired(_)));
    }

    #[test]
    fn rebuild_recovers_from_incompatible_manifest() {
        let data = tempdir().expect("data");
        std::fs::write(
            data.path().join("manifest.json"),
            r#"{"schema_version":999,"extractor_version":999,"revision":1,"documents":{}}"#,
        )
        .expect("write incompatible manifest");

        let index = WorkspaceIndex::open_or_recover_with_privacy(
            data.path(),
            ScannerRegistry::with_default_scanners(),
            SensitiveFilePolicy::default(),
        )
        .expect("recover index");

        assert_eq!(index.stats().expect("stats").documents, 0);
        let base_name = data
            .path()
            .file_name()
            .expect("base name")
            .to_string_lossy()
            .into_owned();
        let backups = std::fs::read_dir(data.path().parent().expect("parent"))
            .expect("read parent")
            .filter_map(Result::ok)
            .filter(|entry| {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                name.starts_with(&base_name) && name.contains(".rebuild-")
            })
            .count();
        assert_eq!(backups, 1);
    }
}
