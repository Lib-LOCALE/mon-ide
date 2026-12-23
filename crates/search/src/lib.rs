use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FuzzyItem {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub score: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectSearchMatch {
    pub path: PathBuf,
    pub rel_path: String,
    pub line_number: usize,
    pub preview: String,
}

/// Filtrage flou ultra-rapide via `nucleo-matcher` (moteur de Helix).
pub fn fuzzy_filter(
    query: &str,
    candidates: &[(String, String, String)], // (id, label, detail)
    limit: usize,
) -> Vec<FuzzyItem> {
    if query.trim().is_empty() {
        return candidates
            .iter()
            .take(limit)
            .map(|(id, label, detail)| FuzzyItem {
                id: id.clone(),
                label: label.clone(),
                detail: detail.clone(),
                score: 0,
            })
            .collect();
    }

    let mut matcher = Matcher::new(Config::DEFAULT.match_paths());
    let pattern = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
    let mut buf = Vec::new();
    let mut matches = Vec::new();

    for (id, label, detail) in candidates {
        let haystack = format!("{label} {detail}");
        let utf32 = Utf32Str::new(&haystack, &mut buf);
        if let Some(score) = pattern.score(utf32, &mut matcher) {
            matches.push(FuzzyItem {
                id: id.clone(),
                label: label.clone(),
                detail: detail.clone(),
                score,
            });
        }
    }

    matches.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.label.cmp(&b.label)));
    matches.truncate(limit);
    matches
}

/// Recherche plein-texte rapide dans les fichiers d'un projet.
pub fn search_in_files(
    files: &[(PathBuf, String)],
    needle: &str,
    max_results: usize,
) -> Vec<ProjectSearchMatch> {
    if needle.is_empty() {
        return Vec::new();
    }
    let needle_lower = needle.to_lowercase();
    let mut results = Vec::new();

    for (path, rel_path) in files {
        let Ok(content) = fs::read_to_string(path) else {
            continue;
        };
        for (idx, line) in content.lines().enumerate() {
            if line.to_lowercase().contains(&needle_lower) {
                results.push(ProjectSearchMatch {
                    path: path.clone(),
                    rel_path: rel_path.clone(),
                    line_number: idx + 1,
                    preview: line.trim().chars().take(100).collect(),
                });
                if results.len() >= max_results {
                    return results;
                }
            }
        }
    }
    results
}

/// Actions de la palette : identifiant, libellé, raccourci.
pub fn default_commands() -> Vec<(String, String, String)> {
    [
        ("cmd:quick_open", "Ouvrir un fichier du projet", "Ctrl+P"),
        ("cmd:find", "Chercher dans le fichier", "Ctrl+F"),
        ("cmd:edit", "Modifier ou revenir en lecture", "Ctrl+E"),
        ("cmd:save", "Enregistrer", "Ctrl+S"),
        ("cmd:new", "Nouveau fichier", "Ctrl+N"),
        (
            "cmd:toggle_sidebar",
            "Afficher ou cacher les fichiers",
            "Ctrl+B",
        ),
        ("cmd:toggle_terminal", "Afficher ou cacher la console", ""),
        ("cmd:zoom_in", "Agrandir le texte", "Ctrl++"),
        ("cmd:zoom_out", "Réduire le texte", "Ctrl+-"),
        ("cmd:theme_frappe", "Couleurs : Frappé", ""),
        ("cmd:theme_macchiato", "Couleurs : Macchiato", ""),
        ("cmd:theme_mocha", "Couleurs : Mocha", ""),
        ("cmd:theme_latte", "Couleurs : Latte (clair)", ""),
        ("cmd:about", "À propos", ""),
    ]
    .map(|(id, libelle, raccourci)| (id.into(), libelle.into(), raccourci.into()))
    .to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nucleo_fuzzy_matcher_ranks_relevant_files_first() {
        let items = vec![
            ("1".into(), "src/main.rs".into(), "mon-ide".into()),
            (
                "2".into(),
                "crates/editor-core/src/lib.rs".into(),
                "editor".into(),
            ),
            ("3".into(), "ui/themes/mocha.slint".into(), "theme".into()),
        ];
        let hits = fuzzy_filter("mocha", &items, 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "3");
    }
}
