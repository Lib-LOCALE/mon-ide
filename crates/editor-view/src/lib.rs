use editor_core::{Position, TextBuffer};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use syntax::{CatppuccinFlavor, EtatColoration, StyledSpan, SyntaxEngine};

/// Un état de coloration est gardé toutes les `PAS` lignes.
const PAS: usize = 64;
/// Temps maximal passé à colorier par image ; le reste continue à l'image suivante.
const BUDGET: Duration = Duration::from_millis(6);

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
    /// `reperes[i]` = état avant la ligne `i * PAS`, valable depuis le début du fichier.
    reperes: Vec<EtatColoration>,
    /// Ligne suivant la dernière coloriée, et l'état à cet endroit : le défilement continue de là.
    suite: Option<(usize, EtatColoration)>,
    /// Les couleurs affichées sont provisoires : le début du fichier n'est pas encore lu.
    provisoire: bool,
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
    /// Vrai tant qu'il faut rappeler [`Self::build_visible_lines`] pour finir la coloration.
    pub fn coloration_provisoire(&self) -> bool {
        self.cache.borrow().provisoire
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

    fn colorier(
        cache: &mut LineHighlightCache,
        buffer: &TextBuffer,
        moteur: &SyntaxEngine,
        flavor: CatppuccinFlavor,
        start: usize,
        end: usize,
    ) {
        if cache.reperes.is_empty() {
            cache
                .reperes
                .push(moteur.etat_initial(buffer.path(), flavor));
        }
        if cache.reperes[0].est_brut() {
            cache.provisoire = false;
            let mut etat = cache.reperes[0].clone();
            let rendu =
                moteur.colorier(&mut etat, flavor, (start..end).map(|l| buffer.line_text(l)));
            cache.lines.extend((start..end).zip(rendu));
            return;
        }
        let voulu = start / PAS;
        let debut = Instant::now();
        while cache.reperes.len() <= voulu && debut.elapsed() < BUDGET {
            let ligne = (cache.reperes.len() - 1) * PAS;
            let mut etat = cache.reperes[cache.reperes.len() - 1].clone();
            moteur.colorier(
                &mut etat,
                flavor,
                (ligne..ligne + PAS).map(|l| buffer.line_text(l)),
            );
            cache.reperes.push(etat);
        }

        let etait_provisoire = cache.provisoire;
        cache.provisoire = cache.reperes.len() <= voulu;
        let mut depart = voulu * PAS;
        let mut etat = match cache.reperes.get(voulu) {
            Some(etat) => etat.clone(),
            None => moteur.etat_initial(buffer.path(), flavor),
        };
        let mut fin = end;
        if cache.provisoire || etait_provisoire {
            cache.lines.clear();
            cache.suite = None;
        } else if let Some((ligne, suite)) = cache
            .suite
            .take_if(|(l, _)| (start..end).contains(l))
            .filter(|(l, _)| (start..*l).all(|i| cache.lines.contains_key(&i)))
        {
            (depart, etat) = (ligne, suite);
        } else {
            // En remontant, le bas de l'écran est déjà colorié.
            while fin > start && cache.lines.contains_key(&(fin - 1)) {
                fin -= 1;
            }
        }
        let rendu = moteur.colorier(
            &mut etat,
            flavor,
            (depart..fin).map(|l| buffer.line_text(l)),
        );
        cache.lines.extend((depart..fin).zip(rendu));
        if !cache.provisoire && fin == end {
            cache.suite = Some((end, etat));
        }
    }

    /// Calcule uniquement les lignes visibles et leurs tokens colorés pour Slint.
    /// Tant que `syntax_engine` vaut `None`, renvoie les lignes en texte simple sans bloquer.
    pub fn build_visible_lines(
        &self,
        buffer: &TextBuffer,
        syntax_engine: Option<&SyntaxEngine>,
        flavor: CatppuccinFlavor,
    ) -> Vec<VisibleLine> {
        let total = buffer.line_count();
        let start = self.first_visible_line.min(total.saturating_sub(1));
        let end = (start + self.visible_line_count.max(1)).min(total);

        let version = buffer.version();
        let highlighted: Vec<Vec<StyledSpan>> = if let Some(syntax_engine) = syntax_engine {
            let mut cache = self.cache.borrow_mut();
            if cache.flavor != Some(flavor) {
                *cache = LineHighlightCache::default();
                cache.flavor = Some(flavor);
            }
            let modifie = buffer.prendre_modification();
            if cache.buffer_version != version || modifie.is_some() {
                cache.buffer_version = version;
                let ligne = modifie.unwrap_or(0);
                cache.lines.retain(|l, _| *l < ligne);
                cache.reperes.truncate(ligne / PAS + 1);
                cache.suite.take_if(|(l, _)| *l > ligne);
            }

            if cache.provisoire || !(start..end).all(|l| cache.lines.contains_key(&l)) {
                Self::colorier(&mut cache, buffer, syntax_engine, flavor, start, end);
            }

            (start..end)
                .map(|idx| cache.lines.get(&idx).cloned().unwrap_or_default())
                .collect()
        } else {
            let mut cache = self.cache.borrow_mut();
            cache.provisoire = false;
            cache.lines.clear();
            let (r, g, b) = flavor.syntax_colors().text;
            (start..end)
                .map(|idx| {
                    let text = buffer.line_text(idx).replace('\t', "    ");
                    if text.is_empty() {
                        Vec::new()
                    } else {
                        vec![StyledSpan {
                            text,
                            r,
                            g,
                            b,
                            bold: false,
                            italic: false,
                        }]
                    }
                })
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
            let cursor_col = if is_active {
                Some(buffer.colonne_affichee(line_idx, cursor.column))
            } else {
                None
            };

            let (selection_start_col, selection_end_col) =
                if has_sel && line_idx >= sel_start.line && line_idx <= sel_end.line {
                    let s_col = if line_idx == sel_start.line {
                        buffer.colonne_affichee(line_idx, sel_start.column)
                    } else {
                        0
                    };
                    let e_col = if line_idx == sel_end.line {
                        buffer.colonne_affichee(line_idx, sel_end.column)
                    } else {
                        // La sélection inclut le saut de ligne : afficher jusqu'à la fin + 1 colonne
                        (buffer.colonne_affichee(line_idx, line_len) + 1).max(s_col + 1)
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
    fn affiche_sans_bloquer_avant_arrivee_de_la_coloration() {
        let mut buffer = TextBuffer::from_text("pub fn salut() {\n\tlet x = 42;\n}\n");
        buffer.set_path(Some(std::path::PathBuf::from("demo.rs")));
        let viewport = EditorViewport::default();
        let texte_brut = CatppuccinFlavor::Mocha.syntax_colors().text;

        let brut = viewport.build_visible_lines(&buffer, None, CatppuccinFlavor::Mocha);
        assert!(!viewport.coloration_provisoire());
        assert_eq!(brut[0].spans.len(), 1);
        assert_eq!(
            (brut[0].spans[0].r, brut[0].spans[0].g, brut[0].spans[0].b),
            texte_brut
        );
        assert_eq!(brut[1].spans[0].text, "    let x = 42;");

        let syntax = SyntaxEngine::new();
        let colore = viewport.build_visible_lines(&buffer, Some(&syntax), CatppuccinFlavor::Mocha);
        let mot_cle = CatppuccinFlavor::Mocha.syntax_colors().keyword;
        assert!(colore[0].spans.len() > 1);
        assert_eq!(
            (
                colore[0].spans[0].r,
                colore[0].spans[0].g,
                colore[0].spans[0].b
            ),
            mot_cle
        );
    }

    #[test]
    fn un_long_commentaire_reste_un_commentaire_apres_un_saut() {
        let texte = format!(
            "/*\n{}*/\nfn fin() {{}}\n",
            "let faux = 1;\n".repeat(20_000)
        );
        let mut buffer = TextBuffer::from_text(&texte);
        buffer.set_path(Some(std::path::PathBuf::from("commentaire.rs")));
        let syntax = SyntaxEngine::new();
        let mut vue = EditorViewport::with_capacity(19_000, 30);
        let gris = CatppuccinFlavor::Mocha.syntax_colors().comment;
        let finir = |vue: &EditorViewport, buffer: &TextBuffer| {
            loop {
                let t = Instant::now();
                let lignes =
                    vue.build_visible_lines(buffer, Some(&syntax), CatppuccinFlavor::Mocha);
                assert!(t.elapsed() < Duration::from_millis(100), "image bloquée");
                if !vue.coloration_provisoire() {
                    return lignes;
                }
            }
        };
        let s = finir(&vue, &buffer)[5].spans[0].clone();
        assert_eq!((s.r, s.g, s.b), gris);

        // Retirer l'ouverture du commentaire recolore la suite.
        buffer.set_cursor(Position { line: 0, column: 0 }, false);
        buffer.set_cursor(Position { line: 0, column: 2 }, true);
        buffer.insert_text("");
        vue.scroll_to(10, buffer.line_count());
        let s = finir(&vue, &buffer)[5].spans[0].clone();
        assert_ne!((s.r, s.g, s.b), gris);
    }

    #[test]
    fn defiler_donne_les_memes_couleurs_que_tout_lire_d_un_coup() {
        let bloc = "/* note\nsuite */ fn a() -> u8 { 1 }\nlet s = \"x\";\n";
        let mut buffer = TextBuffer::from_text(&bloc.repeat(120));
        buffer.set_path(Some(std::path::PathBuf::from("a.rs")));
        let (syntax, flavor) = (SyntaxEngine::new(), CatppuccinFlavor::Frappe);
        let total = buffer.line_count();
        let entier = EditorViewport::with_capacity(0, total);
        let attendu = entier.build_visible_lines(&buffer, Some(&syntax), flavor);
        let mut vue = EditorViewport::with_capacity(0, 30);
        for pas in [3, 3, 40, 3, -3, -3, -60, 3, 150, 3, -3, 3, -90, -3, 3] {
            vue.scroll_by(pas, total);
            loop {
                let lignes = vue.build_visible_lines(&buffer, Some(&syntax), flavor);
                if vue.coloration_provisoire() {
                    continue;
                }
                let debut = vue.first_visible_line;
                assert_eq!(
                    lignes[..],
                    attendu[debut..debut + lignes.len()],
                    "ligne {debut}"
                );
                break;
            }
        }
    }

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

        let lines = viewport.build_visible_lines(&buffer, Some(&syntax), CatppuccinFlavor::Mocha);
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
        let lines = viewport.build_visible_lines(&buffer, Some(&syntax), CatppuccinFlavor::Mocha);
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
        while viewport.coloration_provisoire() {
            let _ = viewport.build_visible_lines(&buffer, Some(&syntax), CatppuccinFlavor::Mocha);
        }
        let t_drag = std::time::Instant::now();
        for step in 0..50 {
            buffer.set_cursor(
                Position {
                    line: 5_000 + (step % 15),
                    column: step % 20,
                },
                true,
            );
            let _ = viewport.build_visible_lines(&buffer, Some(&syntax), CatppuccinFlavor::Mocha);
        }
        let drag_elapsed = t_drag.elapsed();
        assert!(
            drag_elapsed.as_millis() < 5,
            "Sélection à la souris pas assez fluide (50 frames = {drag_elapsed:?})"
        );
    }
}
