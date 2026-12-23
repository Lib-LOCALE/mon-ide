use ropey::Rope;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use unicode_segmentation::UnicodeSegmentation;

/// Position logique dans le document (ligne et colonne en caractères, 0-indexées).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

/// Plage de sélection entre une ancre et la tête du curseur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Selection {
    pub anchor: Position,
    pub head: Position,
}

impl Selection {
    pub fn caret(pos: Position) -> Self {
        Self {
            anchor: pos,
            head: pos,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    pub fn ordered(&self) -> (Position, Position) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }
}

#[derive(Debug, Clone)]
struct EditOperation {
    char_idx: usize,
    deleted: String,
    inserted: String,
    selection_before: Selection,
    selection_after: Selection,
}

/// Buffer d'édition principal basé sur `ropey::Rope`.
/// Garantit des insertions/suppressions O(log N) même sur des fichiers de 10 Mo+.
pub struct TextBuffer {
    rope: Rope,
    path: Option<PathBuf>,
    selection: Selection,
    desired_column: usize,
    dirty: bool,
    /// Taille de l'historique au dernier enregistrement ; `None` si cet état n'est plus atteignable.
    enregistre_a: Option<usize>,
    /// Première ligne touchée depuis le dernier affichage (la coloration repart de là).
    modifie_depuis: Cell<Option<usize>>,
    version: u64,
    undo_stack: Vec<EditOperation>,
    redo_stack: Vec<EditOperation>,
}

impl Default for TextBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl TextBuffer {
    pub fn new() -> Self {
        Self {
            rope: Rope::from_str(""),
            path: None,
            selection: Selection::default(),
            desired_column: 0,
            dirty: false,
            enregistre_a: Some(0),
            modifie_depuis: Cell::new(None),
            version: 0,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn from_text(text: &str) -> Self {
        Self {
            rope: Rope::from_str(text),
            path: None,
            selection: Selection::default(),
            desired_column: 0,
            dirty: false,
            enregistre_a: Some(0),
            modifie_depuis: Cell::new(None),
            version: 0,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn from_file(path: impl AsRef<Path>) -> std::io::Result<Self> {
        let path_ref = path.as_ref();
        let content = fs::read_to_string(path_ref)?;
        Ok(Self {
            rope: Rope::from_str(&content),
            path: Some(path_ref.to_path_buf()),
            selection: Selection::default(),
            desired_column: 0,
            dirty: false,
            enregistre_a: Some(0),
            modifie_depuis: Cell::new(None),
            version: 0,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        })
    }

    pub fn save(&mut self) -> std::io::Result<()> {
        if let Some(ref path) = self.path {
            let content = self.rope.to_string();
            let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
            fs::write(&tmp, content)?;
            fs::rename(&tmp, path)?;
            self.dirty = false;
            self.enregistre_a = Some(self.undo_stack.len());
            Ok(())
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "Aucun chemin associé à ce buffer",
            ))
        }
    }

    pub fn save_as(&mut self, path: impl AsRef<Path>) -> std::io::Result<()> {
        self.path = Some(path.as_ref().to_path_buf());
        self.save()
    }

    pub fn rope(&self) -> &Rope {
        &self.rope
    }

    pub fn text(&self) -> String {
        self.rope.to_string()
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn set_path(&mut self, path: Option<PathBuf>) {
        self.path = path;
    }

    pub fn title(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Sans titre".to_string())
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    fn noter_modification(&self, char_idx: usize) {
        let ligne = self.rope.char_to_line(char_idx.min(self.rope.len_chars()));
        let avant = self.modifie_depuis.get().unwrap_or(ligne);
        self.modifie_depuis.set(Some(avant.min(ligne)));
    }

    /// Rend la première ligne modifiée depuis le dernier appel.
    pub fn prendre_modification(&self) -> Option<usize> {
        self.modifie_depuis.take()
    }

    /// Colonne à l'écran : une tabulation occupe 4 cases.
    pub fn colonne_affichee(&self, ligne: usize, colonne: usize) -> usize {
        let texte = self.line_text(ligne);
        colonne + 3 * texte.chars().take(colonne).filter(|c| *c == '\t').count()
    }

    /// Inverse de [`Self::colonne_affichee`], pour un clic.
    pub fn colonne_depuis_affichage(&self, ligne: usize, affichee: usize) -> usize {
        let mut case = 0;
        for (i, c) in self.line_text(ligne).chars().enumerate() {
            let largeur = if c == '\t' { 4 } else { 1 };
            if case + largeur > affichee {
                return i + usize::from((affichee - case) * 2 > largeur);
            }
            case += largeur;
        }
        affichee
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn selection(&self) -> Selection {
        self.selection
    }

    pub fn cursor(&self) -> Position {
        self.selection.head
    }

    pub fn line_count(&self) -> usize {
        self.rope.len_lines().max(1)
    }

    pub fn len_bytes(&self) -> usize {
        self.rope.len_bytes()
    }

    pub fn len_chars(&self) -> usize {
        self.rope.len_chars()
    }

    /// Retourne le texte d'une ligne sans le `\n` ou `\r\n` final.
    pub fn line_text(&self, line_idx: usize) -> String {
        if line_idx >= self.rope.len_lines() {
            return String::new();
        }
        let slice = self.rope.line(line_idx);
        let mut s = slice.to_string();
        while s.ends_with('\n') || s.ends_with('\r') {
            s.pop();
        }
        s
    }

    /// Longueur de la ligne en `char` (hors saut de ligne final).
    pub fn line_len_chars(&self, line_idx: usize) -> usize {
        if line_idx >= self.rope.len_lines() {
            return 0;
        }
        let slice = self.rope.line(line_idx);
        let mut len = slice.len_chars();
        if len > 0 && slice.char(len - 1) == '\n' {
            len -= 1;
            if len > 0 && slice.char(len - 1) == '\r' {
                len -= 1;
            }
        }
        len
    }

    pub fn position_to_char_idx(&self, pos: Position) -> usize {
        let clamped_line = pos.line.min(self.rope.len_lines().saturating_sub(1));
        let line_start = self.rope.line_to_char(clamped_line);
        let max_col = self.line_len_chars(clamped_line);
        line_start + pos.column.min(max_col)
    }

    pub fn char_idx_to_position(&self, char_idx: usize) -> Position {
        let clamped = char_idx.min(self.rope.len_chars());
        let line = self.rope.char_to_line(clamped);
        let line_start = self.rope.line_to_char(line);
        Position {
            line,
            column: clamped - line_start,
        }
    }

    pub fn set_cursor(&mut self, pos: Position, extend_selection: bool) {
        let clamped_line = pos.line.min(self.line_count().saturating_sub(1));
        let clamped_col = pos.column.min(self.line_len_chars(clamped_line));
        let target = Position {
            line: clamped_line,
            column: clamped_col,
        };
        if extend_selection {
            self.selection.head = target;
        } else {
            self.selection = Selection::caret(target);
        }
        self.desired_column = target.column;
    }

    /// Sélectionne une ligne entière (clic dans la gouttière des numéros de ligne)
    /// ou étend la sélection par lignes entières lors d'un glisser-déposer.
    pub fn select_line(&mut self, line_idx: usize, extend_selection: bool) {
        let clamped_line = line_idx.min(self.line_count().saturating_sub(1));
        let line_end_pos = if clamped_line + 1 < self.line_count() {
            Position {
                line: clamped_line + 1,
                column: 0,
            }
        } else {
            Position {
                line: clamped_line,
                column: self.line_len_chars(clamped_line),
            }
        };

        if !extend_selection {
            self.selection = Selection {
                anchor: Position {
                    line: clamped_line,
                    column: 0,
                },
                head: line_end_pos,
            };
        } else if clamped_line >= self.selection.anchor.line {
            self.selection.head = line_end_pos;
        } else {
            self.selection.head = Position {
                line: clamped_line,
                column: 0,
            };
        }
        self.desired_column = self.selection.head.column;
    }

    pub fn select_all(&mut self) {
        let last_line = self.line_count().saturating_sub(1);
        let last_col = self.line_len_chars(last_line);
        self.selection = Selection {
            anchor: Position { line: 0, column: 0 },
            head: Position {
                line: last_line,
                column: last_col,
            },
        };
        self.desired_column = last_col;
    }

    pub fn selected_text(&self) -> String {
        if self.selection.is_empty() {
            return String::new();
        }
        let (start, end) = self.selection.ordered();
        let start_idx = self.position_to_char_idx(start);
        let end_idx = self.position_to_char_idx(end);
        self.rope.slice(start_idx..end_idx).to_string()
    }

    fn apply_replace(&mut self, start_idx: usize, end_idx: usize, text: &str) {
        let selection_before = self.selection;
        let deleted = if start_idx < end_idx {
            self.rope.slice(start_idx..end_idx).to_string()
        } else {
            String::new()
        };
        if start_idx < end_idx {
            self.rope.remove(start_idx..end_idx);
        }
        if !text.is_empty() {
            self.rope.insert(start_idx, text);
        }
        let new_char_idx = start_idx + text.chars().count();
        let new_pos = self.char_idx_to_position(new_char_idx);
        self.selection = Selection::caret(new_pos);
        self.desired_column = new_pos.column;
        if self.enregistre_a.is_some_and(|n| n > self.undo_stack.len()) {
            self.enregistre_a = None;
        }
        self.dirty = true;
        self.noter_modification(start_idx);
        self.version = self.version.wrapping_add(1);
        self.redo_stack.clear();
        self.undo_stack.push(EditOperation {
            char_idx: start_idx,
            deleted,
            inserted: text.to_string(),
            selection_before,
            selection_after: self.selection,
        });
    }

    pub fn insert_text(&mut self, text: &str) {
        let (start, end) = self.selection.ordered();
        let start_idx = self.position_to_char_idx(start);
        let end_idx = self.position_to_char_idx(end);
        self.apply_replace(start_idx, end_idx, text);
    }

    pub fn insert_newline_with_indent(&mut self) {
        let current_line = self.selection.ordered().0.line;
        let line_str = self.line_text(current_line);
        let indent: String = line_str
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        let extra = if line_str.trim_end().ends_with('{') || line_str.trim_end().ends_with(':') {
            "    "
        } else {
            ""
        };
        let to_insert = format!("\n{indent}{extra}");
        self.insert_text(&to_insert);
    }

    pub fn insert_tab(&mut self) {
        self.insert_text("    ");
    }

    pub fn delete_backward(&mut self) {
        if !self.selection.is_empty() {
            let (start, end) = self.selection.ordered();
            let s_idx = self.position_to_char_idx(start);
            let e_idx = self.position_to_char_idx(end);
            self.apply_replace(s_idx, e_idx, "");
            return;
        }
        let head_idx = self.position_to_char_idx(self.selection.head);
        if head_idx == 0 {
            return;
        }
        // Reculer d'un graphème Unicode complet (accents combinés, emojis)
        let pos = self.selection.head;
        let step_chars = if pos.column > 0 {
            let line = self.line_text(pos.line);
            let prefix: String = line.chars().take(pos.column).collect();
            prefix
                .graphemes(true)
                .next_back()
                .map(|g| g.chars().count())
                .unwrap_or(1)
        } else {
            // Fusion avec la ligne précédente (gérer \r\n ou \n)
            if head_idx >= 2
                && self.rope.char(head_idx - 1) == '\n'
                && self.rope.char(head_idx - 2) == '\r'
            {
                2
            } else {
                1
            }
        };
        let start_idx = head_idx.saturating_sub(step_chars);
        self.apply_replace(start_idx, head_idx, "");
    }

    pub fn delete_forward(&mut self) {
        if !self.selection.is_empty() {
            let (start, end) = self.selection.ordered();
            let s_idx = self.position_to_char_idx(start);
            let e_idx = self.position_to_char_idx(end);
            self.apply_replace(s_idx, e_idx, "");
            return;
        }
        let head_idx = self.position_to_char_idx(self.selection.head);
        if head_idx >= self.rope.len_chars() {
            return;
        }
        let pos = self.selection.head;
        let line = self.line_text(pos.line);
        let line_len = line.chars().count();
        let step_chars = if pos.column < line_len {
            let suffix: String = line.chars().skip(pos.column).collect();
            suffix
                .graphemes(true)
                .next()
                .map(|g| g.chars().count())
                .unwrap_or(1)
        } else if head_idx + 1 < self.rope.len_chars()
            && self.rope.char(head_idx) == '\r'
            && self.rope.char(head_idx + 1) == '\n'
        {
            2
        } else {
            1
        };
        let end_idx = (head_idx + step_chars).min(self.rope.len_chars());
        self.apply_replace(head_idx, end_idx, "");
    }

    pub fn move_left(&mut self, extend: bool) {
        if !extend && !self.selection.is_empty() {
            let (start, _) = self.selection.ordered();
            self.set_cursor(start, false);
            return;
        }
        let pos = self.selection.head;
        if pos.column > 0 {
            let line = self.line_text(pos.line);
            let prefix: String = line.chars().take(pos.column).collect();
            let step = prefix
                .graphemes(true)
                .next_back()
                .map(|g| g.chars().count())
                .unwrap_or(1);
            self.set_cursor(
                Position {
                    line: pos.line,
                    column: pos.column.saturating_sub(step),
                },
                extend,
            );
        } else if pos.line > 0 {
            let prev_line = pos.line - 1;
            let prev_len = self.line_len_chars(prev_line);
            self.set_cursor(
                Position {
                    line: prev_line,
                    column: prev_len,
                },
                extend,
            );
        }
    }

    pub fn move_right(&mut self, extend: bool) {
        if !extend && !self.selection.is_empty() {
            let (_, end) = self.selection.ordered();
            self.set_cursor(end, false);
            return;
        }
        let pos = self.selection.head;
        let line = self.line_text(pos.line);
        let line_len = line.chars().count();
        if pos.column < line_len {
            let suffix: String = line.chars().skip(pos.column).collect();
            let step = suffix
                .graphemes(true)
                .next()
                .map(|g| g.chars().count())
                .unwrap_or(1);
            self.set_cursor(
                Position {
                    line: pos.line,
                    column: (pos.column + step).min(line_len),
                },
                extend,
            );
        } else if pos.line + 1 < self.line_count() {
            self.set_cursor(
                Position {
                    line: pos.line + 1,
                    column: 0,
                },
                extend,
            );
        }
    }

    pub fn move_up(&mut self, extend: bool) {
        let pos = self.selection.head;
        let desired = self.desired_column;
        if pos.line > 0 {
            let target_line = pos.line - 1;
            let max_col = self.line_len_chars(target_line);
            let target = Position {
                line: target_line,
                column: desired.min(max_col),
            };
            if extend {
                self.selection.head = target;
            } else {
                self.selection = Selection::caret(target);
            }
        } else {
            self.set_cursor(Position { line: 0, column: 0 }, extend);
        }
    }

    pub fn move_down(&mut self, extend: bool) {
        let pos = self.selection.head;
        let desired = self.desired_column;
        if pos.line + 1 < self.line_count() {
            let target_line = pos.line + 1;
            let max_col = self.line_len_chars(target_line);
            let target = Position {
                line: target_line,
                column: desired.min(max_col),
            };
            if extend {
                self.selection.head = target;
            } else {
                self.selection = Selection::caret(target);
            }
        } else {
            let last = self.line_count().saturating_sub(1);
            let max_col = self.line_len_chars(last);
            self.set_cursor(
                Position {
                    line: last,
                    column: max_col,
                },
                extend,
            );
        }
    }

    pub fn move_page_up(&mut self, page_lines: usize, extend: bool) {
        let pos = self.selection.head;
        let desired = self.desired_column;
        let target_line = pos.line.saturating_sub(page_lines.max(1));
        let max_col = self.line_len_chars(target_line);
        let target = Position {
            line: target_line,
            column: desired.min(max_col),
        };
        if extend {
            self.selection.head = target;
        } else {
            self.selection = Selection::caret(target);
        }
    }

    pub fn move_page_down(&mut self, page_lines: usize, extend: bool) {
        let pos = self.selection.head;
        let desired = self.desired_column;
        let target_line = (pos.line + page_lines.max(1)).min(self.line_count().saturating_sub(1));
        let max_col = self.line_len_chars(target_line);
        let target = Position {
            line: target_line,
            column: desired.min(max_col),
        };
        if extend {
            self.selection.head = target;
        } else {
            self.selection = Selection::caret(target);
        }
    }

    pub fn move_home(&mut self, extend: bool) {
        let line = self.selection.head.line;
        let text = self.line_text(line);
        let first_non_ws = text
            .chars()
            .position(|c| c != ' ' && c != '\t')
            .unwrap_or(0);
        let target_col = if self.selection.head.column == first_non_ws {
            0
        } else {
            first_non_ws
        };
        self.set_cursor(
            Position {
                line,
                column: target_col,
            },
            extend,
        );
    }

    pub fn move_end(&mut self, extend: bool) {
        let line = self.selection.head.line;
        let end_col = self.line_len_chars(line);
        self.set_cursor(
            Position {
                line,
                column: end_col,
            },
            extend,
        );
    }

    pub fn undo(&mut self) -> bool {
        let Some(op) = self.undo_stack.pop() else {
            return false;
        };
        let inserted_chars = op.inserted.chars().count();
        if inserted_chars > 0 {
            self.rope.remove(op.char_idx..op.char_idx + inserted_chars);
        }
        if !op.deleted.is_empty() {
            self.rope.insert(op.char_idx, &op.deleted);
        }
        self.selection = op.selection_before;
        self.desired_column = self.selection.head.column;
        self.dirty = self.enregistre_a != Some(self.undo_stack.len());
        self.noter_modification(op.char_idx);
        self.version = self.version.wrapping_add(1);
        self.redo_stack.push(op);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(op) = self.redo_stack.pop() else {
            return false;
        };
        let deleted_chars = op.deleted.chars().count();
        if deleted_chars > 0 {
            self.rope.remove(op.char_idx..op.char_idx + deleted_chars);
        }
        if !op.inserted.is_empty() {
            self.rope.insert(op.char_idx, &op.inserted);
        }
        self.selection = op.selection_after;
        self.desired_column = self.selection.head.column;
        self.noter_modification(op.char_idx);
        self.version = self.version.wrapping_add(1);
        self.undo_stack.push(op);
        self.dirty = self.enregistre_a != Some(self.undo_stack.len());
        true
    }

    /// Recherche toutes les occurrences d'une sous-chaîne et retourne leurs positions de départ.
    pub fn find_all(&self, needle: &str, case_sensitive: bool) -> Vec<(Position, Position)> {
        if needle.is_empty() {
            return Vec::new();
        }
        let haystack = self.rope.to_string();
        let needle_chars = needle.chars().count();
        let mut results = Vec::new();

        if case_sensitive {
            for (byte_idx, _) in haystack.match_indices(needle) {
                let char_idx = self.rope.byte_to_char(byte_idx);
                let start = self.char_idx_to_position(char_idx);
                let end = self.char_idx_to_position(char_idx + needle_chars);
                results.push((start, end));
            }
        } else {
            let lower_haystack = haystack.to_lowercase();
            let lower_needle = needle.to_lowercase();
            // Alignement par lignes pour éviter tout décalage d'octets UTF-8 lors de to_lowercase()
            for line_idx in 0..self.line_count() {
                let line_orig = self.line_text(line_idx);
                let line_low = line_orig.to_lowercase();
                for (byte_pos, _) in line_low.match_indices(&lower_needle) {
                    let col_start = line_low[..byte_pos].chars().count();
                    let col_end = col_start + needle_chars;
                    results.push((
                        Position {
                            line: line_idx,
                            column: col_start,
                        },
                        Position {
                            line: line_idx,
                            column: col_end,
                        },
                    ));
                }
            }
            let _ = lower_haystack;
        }
        results
    }

    pub fn replace_next(&mut self, needle: &str, replacement: &str, case_sensitive: bool) -> bool {
        let matches = self.find_all(needle, case_sensitive);
        if matches.is_empty() {
            return false;
        }
        let current = self.selection.ordered().0;
        let target = matches
            .iter()
            .find(|(start, _)| *start >= current)
            .or_else(|| matches.first())
            .copied();

        if let Some((start, end)) = target {
            let s_idx = self.position_to_char_idx(start);
            let e_idx = self.position_to_char_idx(end);
            self.apply_replace(s_idx, e_idx, replacement);
            true
        } else {
            false
        }
    }

    pub fn replace_all(&mut self, needle: &str, replacement: &str, case_sensitive: bool) -> usize {
        let matches = self.find_all(needle, case_sensitive);
        if matches.is_empty() {
            return 0;
        }
        let count = matches.len();
        // Remplacement de la fin vers le début pour préserver les index
        for (start, end) in matches.into_iter().rev() {
            let s_idx = self.position_to_char_idx(start);
            let e_idx = self.position_to_char_idx(end);
            self.apply_replace(s_idx, e_idx, replacement);
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annuler_apres_enregistrement_signale_un_fichier_modifie() {
        let chemin = std::env::temp_dir().join(format!("mon-ide-{}.txt", std::process::id()));
        let mut buf = TextBuffer::from_text("a");
        buf.insert_text("b");
        buf.save_as(&chemin).unwrap();
        assert!(!buf.is_dirty());
        buf.undo();
        assert!(buf.is_dirty());
        buf.redo();
        assert!(!buf.is_dirty());
        buf.undo();
        buf.insert_text("c");
        assert!(buf.is_dirty());
        std::fs::remove_file(chemin).unwrap();
    }

    #[test]
    fn les_tabulations_gardent_le_curseur_sur_le_bon_caractere() {
        let buf = TextBuffer::from_text("\tlet a;");
        assert_eq!(buf.colonne_affichee(0, 1), 4);
        assert_eq!(buf.colonne_depuis_affichage(0, 4), 1);
        assert_eq!(buf.colonne_depuis_affichage(0, 7), 4);
        assert_eq!(buf.colonne_depuis_affichage(0, 1), 0);
    }

    #[test]
    fn rope_insert_delete_and_undo_redo_with_french_accents() {
        let mut buf = TextBuffer::from_text("fn main() {\n    println!(\"Bonjour\");\n}\n");
        assert_eq!(buf.line_count(), 4);
        buf.set_cursor(
            Position {
                line: 1,
                column: 21,
            },
            false,
        );
        buf.insert_text(" à tous 🦀");
        assert_eq!(buf.line_text(1), "    println!(\"Bonjour à tous 🦀\");");
        assert!(buf.is_dirty());

        // Suppression du crabe emoji en une seule opération grapheme
        buf.delete_backward();
        assert_eq!(buf.line_text(1), "    println!(\"Bonjour à tous \");");

        // Undo restaure l'emoji
        assert!(buf.undo());
        assert_eq!(buf.line_text(1), "    println!(\"Bonjour à tous 🦀\");");

        // Redo le supprime à nouveau
        assert!(buf.redo());
        assert_eq!(buf.line_text(1), "    println!(\"Bonjour à tous \");");
    }

    #[test]
    fn find_and_replace_preserves_utf8_positions() {
        let mut buf = TextBuffer::from_text("let café = 1;\nlet café = 2;\n");
        let found = buf.find_all("café", false);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].0, Position { line: 0, column: 4 });
        let replaced = buf.replace_all("café", "thé", true);
        assert_eq!(replaced, 2);
        assert_eq!(buf.text(), "let thé = 1;\nlet thé = 2;\n");
    }

    #[test]
    fn large_buffer_1mb_insertion_at_start_is_fast() {
        let line =
            "pub fn calcul_rapide(x: i64) -> i64 { x * 42 + 7 } // commentaire français accentué\n";
        let repeated = line.repeat(12_500); // ~1.06 Mo
        let mut buf = TextBuffer::from_text(&repeated);
        assert!(buf.len_bytes() > 1_000_000);
        let start = std::time::Instant::now();
        buf.set_cursor(Position { line: 0, column: 0 }, false);
        buf.insert_text("// Entête inséré en début de fichier de 1 Mo\n");
        let elapsed = start.elapsed();
        assert!(
            elapsed.as_millis() < 25,
            "Insertion trop lente: {elapsed:?}"
        );
        assert_eq!(
            buf.line_text(0),
            "// Entête inséré en début de fichier de 1 Mo"
        );
    }
}
