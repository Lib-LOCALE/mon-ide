use std::path::Path;

/// Lecture légère de la branche Git active sans dépendance C (compatible futur `gix` V2).
pub fn read_head_branch(workspace_root: &Path) -> Option<String> {
    let mut current = Some(workspace_root);
    while let Some(dir) = current {
        let head_file = dir.join(".git/HEAD");
        if let Ok(content) = std::fs::read_to_string(&head_file) {
            let trimmed = content.trim();
            if let Some(rest) = trimmed.strip_prefix("ref: refs/heads/") {
                return Some(rest.to_string());
            }
            return Some(trimmed.chars().take(7).collect());
        }
        current = dir.parent();
    }
    None
}
