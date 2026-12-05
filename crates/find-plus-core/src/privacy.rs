//! Local-only index privacy policy.

use std::path::Path;

/// Paths whose text should not be persisted by default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SensitiveFilePolicy {
    denied_extensions: Vec<String>,
    persist_sensitive: bool,
}

impl Default for SensitiveFilePolicy {
    fn default() -> Self {
        Self {
            denied_extensions: ["pem", "key", "p12", "pfx", "ppk", "kdbx"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            persist_sensitive: false,
        }
    }
}

impl SensitiveFilePolicy {
    pub fn with_persist_sensitive(mut self, persist_sensitive: bool) -> Self {
        self.persist_sensitive = persist_sensitive;
        self
    }

    pub fn persists(&self, path: &Path) -> bool {
        self.persist_sensitive || !self.is_sensitive(path)
    }

    /// Returns true when file contents must stay in memory by default.
    pub fn is_sensitive(&self, path: &Path) -> bool {
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            return true;
        };
        let lower_name = file_name.to_ascii_lowercase();

        lower_name == ".env"
            || lower_name.starts_with(".env.")
            || matches!(
                lower_name.as_str(),
                ".npmrc"
                    | ".yarnrc"
                    | ".git-credentials"
                    | ".gitconfig"
                    | "id_rsa"
                    | "id_ed25519"
                    | "credentials"
                    | "secrets.json"
            )
            || path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| {
                    self.denied_extensions
                        .iter()
                        .any(|denied| denied.eq_ignore_ascii_case(extension))
                })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_and_private_keys_are_persistently_sensitive() {
        let policy = SensitiveFilePolicy::default();

        assert!(policy.is_sensitive(Path::new(".env.local")));
        assert!(policy.is_sensitive(Path::new(".git-credentials")));
        assert!(policy.is_sensitive(Path::new("server.pem")));
        assert!(policy.is_sensitive(Path::new("id_ed25519")));
    }

    #[test]
    fn ordinary_source_files_are_not_sensitive() {
        let policy = SensitiveFilePolicy::default();

        assert!(!policy.is_sensitive(Path::new("src/main.rs")));
        assert!(!policy.is_sensitive(Path::new("README.md")));
    }
}
