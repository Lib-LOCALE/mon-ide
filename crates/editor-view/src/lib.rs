use editor_core::{Position, TextBuffer};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;
use syntax::{CatppuccinFlavor, StyledSpan, SyntaxEngine};

/// Ligne préparée pour l'affichage virtualisé dans Slint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisibleLine {
    pub line_index: usize,
    pub line_number: usize,
    pub is_active: bool,
    pub cursor_col: Option<usize>,
    pub selection_start_col: Option<usize>,
    pub selection_end_col: Option<usize>,
    pub spans: Vec<StyledSpan>,
}

#[derive(Debug, Clone, Default)]
struct LineHighlightCache {
    buffer_version: u64,
    flavor: Option<CatppuccinFlavor>,
    lines: HashMap<usize, Vec<StyledSpan>>,
}

/// État du viewport virtualisé de l'éditeur avec cache de coloration syntaxique par ligne.
#[derive(Debug, Clone)]
pub struct EditorViewport {
    pub first_visible_line: usize,
    pub visible_line_count: usize,
    cache: RefCell<LineHighlightCache>,
}

impl Default for EditorViewport {
    fn default() -> Self {
        Self {
            first_visible_line: 0,
            visible_line_count: 20,
            cache: RefCell::new(LineHighlightCache::default()),
        }
    }
}

impl EditorViewport {
    pub fn with_capacity(first_visible_line: usize, visible_line_count: usize) -> Self {
        Self {
            first_visible_line,
            visible_line_count,
            cache: RefCell::new(LineHighlightCache::default()),
        }
    }
    pub fn scroll_by(&mut self, delta_lines: isize, total_lines: usize) {
        let max_start = total_lines.saturating_sub(1);
        if delta_lines < 0 {
            self.first_visible_line = self
                .first_visible_line
                .saturating_sub(delta_lines.unsigned_abs());
        } else {
            self.first_visible_line =
                (self.first_visible_line + delta_lines as usize).min(max_start);
        }
    }

    pub fn scroll_to(&mut self, line: usize, total_lines: usize) {
        let max_start = total_lines.saturating_sub(1);
        self.first_visible_line = line.min(max_start);
    }

    pub fn ensure_cursor_visible(&mut self, cursor: Position, total_lines: usize) {
        let visible = self.visible_line_count.max(1);
        if cursor.line < self.first_visible_line {
            self.first_visible_line = cursor.line;
        } else if cursor.line >= self.first_visible_line + visible {
            self.first_visible_line = cursor.line.saturating_sub(visible - 1);
        }
        let max_start = total_lines.saturating_sub(1);
        self.first_visible_line = self.first_visible_line.min(max_start);
    }

    /// Calcule uniquement les lignes visibles et leurs tokens colorés pour Slint.
    pub fn build_visible_lines(
        &self,
        buffer: &TextBuffer,
        syntax_engine: &SyntaxEngine,
        flavor: CatppuccinFlavor,
    ) -> Vec<VisibleLine> {
        let total = buffer.line_count();
        let start = self.first_visible_line.min(total.saturating_sub(1));
        let end = (start + self.visible_line_count.max(1)).min(total);

        let version = buffer.version();
        let highlighted: Vec<Vec<StyledSpan>> = {
            let mut cache = self.cache.borrow_mut();
            if cache.buffer_version != version || cache.flavor != Some(flavor) {
                cache.buffer_version = version;
                cache.flavor = Some(flavor);
                cache.lines.clear();
            }

            let all_cached = (start..end).all(|idx| cache.lines.contains_key(&idx));
            if !all_cached {
                let fresh = syntax_engine.highlight_visible_range(
                    total,
                    start,
                    end,
                    buffer.path(),
                    flavor,
                    |idx| buffer.line_text(idx),
                );
                for (offset, spans) in fresh.into_iter().enumerate() {
                    cache.lines.insert(start + offset, spans);
                }
            }

            (start..end)
                .map(|idx| cache.lines.get(&idx).cloned().unwrap_or_default())
                .collect()
        };

        let cursor = buffer.cursor();
        let selection = buffer.selection();
        let (sel_start, sel_end) = selection.ordered();
        let has_sel = !selection.is_empty();

        let mut rows = Vec::with_capacity(end.saturating_sub(start));
        for (offset, spans) in highlighted.into_iter().enumerate() {
            let line_idx = start + offset;
            let line_len = buffer.line_len_chars(line_idx);
            let is_active = cursor.line == line_idx;
            let cursor_col = if is_active { Some(cursor.column) } else { None };

            let (selection_start_col, selection_end_col) =
                if has_sel && line_idx >= sel_start.line && line_idx <= sel_end.line {
                    let s_col = if line_idx == sel_start.line {
                        sel_start.column
                    } else {
                        0
                    };
                    let e_col = if line_idx == sel_end.line {
                        sel_end.column
                    } else {
                        // La sélection inclut le saut de ligne : afficher jusqu'à la fin + 1 colonne
                        (line_len + 1).max(s_col + 1)
                    };
                    if s_col < e_col {
                        (Some(s_col), Some(e_col))
                    } else {
                        (None, None)
                    }
                } else {
                    (None, None)
                };

            rows.push(VisibleLine {
                line_index: line_idx,
                line_number: line_idx + 1,
                is_active,
                cursor_col,
                selection_start_col,
                selection_end_col,
                spans,
            });
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiline_mouse_selection_highlights_all_spanned_lines() {
        let mut buffer = TextBuffer::from_text("ligne zero\n\nligne deux\nligne trois\n");
        let syntax = SyntaxEngine::new();
        let viewport = EditorViewport::default();

        // Glisser-déposer de la fin de la ligne 0 jusqu'au milieu de la ligne 3
        buffer.set_cursor(
            Position {
                line: 0,
                column: 10,
            },
            false,
        );
        buffer.set_cursor(Position { line: 3, column: 5 }, true);

        let lines = viewport.build_visible_lines(&buffer, &syntax, CatppuccinFlavor::Mocha);
        assert_eq!(lines[0].selection_start_col, Some(10));
        assert_eq!(lines[0].selection_end_col, Some(11));
        assert_eq!(lines[1].selection_start_col, Some(0));
        assert_eq!(lines[1].selection_end_col, Some(1)); // ligne vide sélectionnée
        assert_eq!(lines[2].selection_start_col, Some(0));
        assert_eq!(lines[2].selection_end_col, Some(11));
        assert_eq!(lines[3].selection_start_col, Some(0));
        assert_eq!(lines[3].selection_end_col, Some(5));
    }

    #[test]
    fn virtualized_viewport_only_renders_visible_slice_on_huge_buffer() {
        let content: String = (0..10_000)
            .map(|i| format!("let valeur_{i} = {};\n", i * 2))
            .collect();
        let mut buffer = TextBuffer::from_text(&content);
        let syntax = SyntaxEngine::new();
        let mut viewport = EditorViewport::with_capacity(0, 30);

        buffer.set_cursor(
            Position {
                line: 5_000,
                column: 4,
            },
            false,
        );
        viewport.ensure_cursor_visible(buffer.cursor(), buffer.line_count());
        assert!(viewport.first_visible_line <= 5_000);
        assert!(viewport.first_visible_line + viewport.visible_line_count > 5_000);

        let t0 = std::time::Instant::now();
        let lines = viewport.build_visible_lines(&buffer, &syntax, CatppuccinFlavor::Mocha);
        let elapsed = t0.elapsed();

        assert_eq!(lines.len(), 30);
        assert!(
            elapsed.as_millis() < 40,
            "Rendu virtualisé trop lent: {elapsed:?}"
        );
        let active = lines
            .iter()
            .find(|l| l.is_active)
            .expect("ligne active présente");
        assert_eq!(active.line_index, 5_000);
        assert_eq!(active.cursor_col, Some(4));

        // 50 mouvements de souris consécutifs pendant une sélection multi-lignes doivent toucher le cache (< 5 ms total)
        let t_drag = std::time::Instant::now();
        for step in 0..50 {
            buffer.set_cursor(
                Position {
                    line: 5_000 + (step % 15),
                    column: step % 20,
                },
                true,
            );
            let _ = viewport.build_visible_lines(&buffer, &syntax, CatppuccinFlavor::Mocha);
        }
        let drag_elapsed = t_drag.elapsed();
        assert!(
            drag_elapsed.as_millis() < 5,
            "Sélection à la souris pas assez fluide (50 frames = {drag_elapsed:?})"
        );
    }
}
