use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Au-delà, la liste des fichiers s'arrête : ce n'est plus un projet mais un disque.
const FICHIERS_MAX: usize = 50_000;

/// Dossiers d'abord, puis ordre alphabétique, chaque dossier suivi de son contenu.
fn cle_de_tri(e: &FileEntry) -> String {
    let dernier = e.depth;
    Path::new(&e.rel_path)
        .components()
        .enumerate()
        .map(|(i, c)| {
            let rang = if i < dernier || e.is_dir { '0' } else { '1' };
            format!(
                "{rang}{}\u{1}",
                c.as_os_str().to_string_lossy().to_lowercase()
            )
        })
        .collect()
}

/// Entrée aplatie pour l'explorateur de fichiers Slint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    pub path: PathBuf,
    pub rel_path: String,
    pub name: String,
    pub depth: usize,
    pub is_dir: bool,
}

/// Chemin absolu, sans le préfixe `\\?\` que Windows ajoute.
fn chemin_absolu(chemin: &Path) -> PathBuf {
    let Ok(p) = chemin.canonicalize() else {
        return chemin.to_path_buf();
    };
    match p.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(s) if !s.starts_with("UNC") => PathBuf::from(s),
        _ => p,
    }
}

/// Ce qu'on demande d'ouvrir : un dossier, un fichier, ou `fichier:ligne`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cible {
    pub racine: PathBuf,
    pub fichier: Option<PathBuf>,
    /// Numéro de ligne, à partir de 1.
    pub ligne: Option<usize>,
}

impl Cible {
    /// Le fichier demandé, sinon la page d'accueil du dossier.
    pub fn fichier_a_montrer(&self) -> Option<PathBuf> {
        self.fichier.clone().or_else(|| {
            ["README.md", "src/main.rs", "package.json", "Cargo.toml"]
                .map(|f| self.racine.join(f))
                .into_iter()
                .find(|f| f.is_file())
        })
    }

    pub fn lire(argument: &str) -> Self {
        let entier = Path::new(argument);
        let (chemin, ligne) = match argument.rsplit_once(':') {
            Some((debut, n)) if !entier.exists() && Path::new(debut).exists() => {
                (Path::new(debut), n.parse().ok())
            }
            _ => (entier, None),
        };
        let chemin = chemin_absolu(chemin);
        if chemin.is_dir() {
            return Self {
                racine: chemin,
                fichier: None,
                ligne: None,
            };
        }
        let dossier = chemin.parent().unwrap_or(Path::new("."));
        let racine = dossier
            .ancestors()
            .find(|d| d.join(".git").exists())
            .unwrap_or(dossier);
        Self {
            racine: racine.to_path_buf(),
            fichier: Some(chemin.clone()),
            ligne,
        }
    }
}

pub struct ProjectWorkspace {
    root: PathBuf,
    entries: Vec<FileEntry>,
}

impl ProjectWorkspace {
    pub fn open(root: impl AsRef<Path>) -> Self {
        let mut ws = Self::vide(root);
        ws.refresh();
        ws
    }

    /// Projet dont les fichiers ne sont pas encore lus.
    pub fn vide(root: impl AsRef<Path>) -> Self {
        Self {
            root: chemin_absolu(root.as_ref()),
            entries: Vec::new(),
        }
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
            .filter_entry(|entry| {
                let name = entry.file_name().to_string_lossy();
                name != "target" && name != ".git" && name != "node_modules"
            })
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
            if collected.len() >= FICHIERS_MAX {
                break;
            }
        }
        collected.sort_by_cached_key(cle_de_tri);
        self.entries = collected;
    }

    /// Positions des entrées à montrer quand seuls les dossiers `ouverts` sont dépliés.
    pub fn visibles(&self, ouverts: &HashSet<String>) -> Vec<usize> {
        let mut replie = None;
        let mut visibles = Vec::new();
        for (i, e) in self.entries.iter().enumerate() {
            if replie.is_some_and(|profondeur| e.depth > profondeur) {
                continue;
            }
            replie = (e.is_dir && !ouverts.contains(&e.rel_path)).then_some(e.depth);
            visibles.push(i);
        }
        visibles
    }

    /// Dossiers du projet qui contiennent `chemin`, du plus haut au plus profond.
    pub fn dossiers_de(&self, chemin: &Path) -> Vec<String> {
        let Ok(relatif) = chemin.strip_prefix(&self.root) else {
            return Vec::new();
        };
        let mut dossiers: Vec<String> = relatif
            .ancestors()
            .skip(1)
            .filter(|d| !d.as_os_str().is_empty())
            .map(|d| d.to_string_lossy().into_owned())
            .collect();
        dossiers.reverse();
        dossiers
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_cible_retrouve_le_projet_et_la_ligne() {
        let ici = concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs");
        let c = Cible::lire(&format!("{ici}:12"));
        assert_eq!(c.ligne, Some(12));
        assert!(c.racine.join("crates/workspace").is_dir());
        assert!(c.fichier.unwrap().ends_with("lib.rs"));
        assert_eq!(Cible::lire(ici).ligne, None);
        let d = Cible::lire(env!("CARGO_MANIFEST_DIR"));
        assert_eq!(d.fichier, None);
        assert!(!d.racine.to_string_lossy().starts_with(r"\\?"));
    }

    #[test]
    fn les_dossiers_se_deplient_un_par_un() {
        let base = std::env::temp_dir().join(format!("mon-ide-arbre-{}", std::process::id()));
        std::fs::create_dir_all(base.join("src/bas")).unwrap();
        std::fs::create_dir_all(base.join("src-tauri")).unwrap();
        for f in ["a.txt", "src/z.rs", "src/bas/b.rs", "src-tauri/c.rs"] {
            std::fs::write(base.join(f), "").unwrap();
        }
        let ws = ProjectWorkspace::open(&base);
        let noms = |ouverts: &[String]| -> Vec<String> {
            let ouverts = ouverts.iter().cloned().collect();
            ws.visibles(&ouverts)
                .into_iter()
                .map(|i| ws.entries()[i].name.clone())
                .collect()
        };
        assert_eq!(noms(&[]), ["src", "src-tauri", "a.txt"]);
        let ouverts = ws.dossiers_de(&ws.root().join("src").join("bas").join("b.rs"));
        assert_eq!(ouverts.len(), 2);
        assert_eq!(
            noms(&ouverts),
            ["src", "bas", "b.rs", "z.rs", "src-tauri", "a.txt"]
        );
        std::fs::remove_dir_all(base).unwrap();
    }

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
