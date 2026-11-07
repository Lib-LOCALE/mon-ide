use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Entrée aplatie pour l'explorateur de fichiers Slint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    pub path: PathBuf,
    pub rel_path: String,
    pub name: String,
    pub depth: usize,
    pub is_dir: bool,
}

pub struct ProjectWorkspace {
    root: PathBuf,
    entries: Vec<FileEntry>,
}

impl ProjectWorkspace {
    pub fn open(root: impl AsRef<Path>) -> Self {
        let root_path = root
            .as_ref()
            .canonicalize()
            .unwrap_or_else(|_| root.as_ref().to_path_buf());
        let mut ws = Self {
            root: root_path,
            entries: Vec::new(),
        };
        ws.refresh();
        ws
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn project_name(&self) -> String {
        self.root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Projet".to_string())
    }

    pub fn entries(&self) -> &[FileEntry] {
        &self.entries
    }

    pub fn files_only(&self) -> Vec<&FileEntry> {
        self.entries.iter().filter(|e| !e.is_dir).collect()
    }

    pub fn refresh(&mut self) {
        let mut collected = Vec::new();
        let walker = WalkBuilder::new(&self.root)
            .hidden(true)
            .git_ignore(true)
            .git_global(true)
            .git_exclude(true)
            .max_depth(Some(6))
            .filter_entry(|entry| {
                let name = entry.file_name().to_string_lossy();
                name != "target" && name != ".git" && name != "node_modules"
            })
            .sort_by_file_name(|a, b| a.cmp(b))
            .build();

        for result in walker.flatten() {
            let path = result.path().to_path_buf();
            if path == self.root {
                continue;
            }
            let Ok(rel) = path.strip_prefix(&self.root) else {
                continue;
            };
            let rel_path = rel.to_string_lossy().into_owned();
            let depth = rel.components().count().saturating_sub(1);
            let is_dir = result.file_type().map(|ft| ft.is_dir()).unwrap_or(false);
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            collected.push(FileEntry {
                path,
                rel_path,
                name,
                depth,
                is_dir,
            });
            if collected.len() >= 5_000 {
                break;
            }
        }
        self.entries = collected;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexes_workspace_respecting_gitignore_and_skipping_target() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .unwrap()
            .to_path_buf();
        let ws = ProjectWorkspace::open(&root);
        assert!(!ws.entries().is_empty());
        assert!(ws.entries().iter().any(|e| e.name == "Cargo.toml"));
        assert!(!ws.entries().iter().any(|e| e.name == "target"));
    }
}
