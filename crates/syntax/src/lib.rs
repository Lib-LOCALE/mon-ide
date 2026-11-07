use serde::{Deserialize, Serialize};
use std::path::Path;
use syntect::easy::HighlightLines;
use syntect::highlighting::{FontStyle, Style, Theme, ThemeSet};
use syntect::parsing::{SyntaxReference, SyntaxSet};

/// Variantes officielles Catppuccin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CatppuccinFlavor {
    #[default]
    Mocha,
    Latte,
    Frappe,
    Macchiato,
}

impl CatppuccinFlavor {
    pub fn all() -> [Self; 4] {
        [Self::Mocha, Self::Latte, Self::Frappe, Self::Macchiato]
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Mocha => "Catppuccin Mocha",
            Self::Latte => "Catppuccin Latte",
            Self::Frappe => "Catppuccin Frappé",
            Self::Macchiato => "Catppuccin Macchiato",
        }
    }

    pub fn id(&self) -> &'static str {
        match self {
            Self::Mocha => "mocha",
            Self::Latte => "latte",
            Self::Frappe => "frappe",
            Self::Macchiato => "macchiato",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id {
            "latte" => Self::Latte,
            "frappe" => Self::Frappe,
            "macchiato" => Self::Macchiato,
            _ => Self::Mocha,
        }
    }

    pub fn is_light(&self) -> bool {
        matches!(self, Self::Latte)
    }

    /// Palette de coloration syntaxique (R, G, B) adaptée au thème Catppuccin.
    pub fn syntax_colors(&self) -> SyntaxPalette {
        match self {
            Self::Mocha => SyntaxPalette {
                text: (0xcd, 0xd6, 0xf4),
                subtext: (0xa6, 0xad, 0xc8),
                comment: (0x6c, 0x70, 0x86),
                keyword: (0xcb, 0xa6, 0xf7),    // Mauve
                function: (0x89, 0xb4, 0xfa),   // Blue
                string: (0xa6, 0xe3, 0xa1),     // Green
                number: (0xfa, 0xb3, 0x87),     // Peach
                type_name: (0xf9, 0xe2, 0xaf),  // Yellow
                macro_name: (0x94, 0xe2, 0xd5), // Teal
                operator: (0x89, 0xdc, 0xeb),   // Sky
            },
            Self::Latte => SyntaxPalette {
                text: (0x4c, 0x4f, 0x69),
                subtext: (0x6c, 0x6f, 0x85),
                comment: (0x8c, 0x8f, 0xa1),
                keyword: (0x88, 0x39, 0xef),    // Mauve
                function: (0x1e, 0x66, 0xf5),   // Blue
                string: (0x40, 0xa0, 0x2b),     // Green
                number: (0xfe, 0x64, 0x0b),     // Peach
                type_name: (0xdf, 0x8e, 0x1d),  // Yellow
                macro_name: (0x17, 0x92, 0x99), // Teal
                operator: (0x04, 0xa5, 0xe5),   // Sky
            },
            Self::Frappe => SyntaxPalette {
                text: (0xc6, 0xd0, 0xf5),
                subtext: (0xa5, 0xad, 0xce),
                comment: (0x73, 0x79, 0x94),
                keyword: (0xca, 0x9e, 0xe6),    // Mauve
                function: (0x8c, 0xaa, 0xee),   // Blue
                string: (0xa6, 0xd1, 0x89),     // Green
                number: (0xef, 0x9f, 0x76),     // Peach
                type_name: (0xe5, 0xc8, 0x90),  // Yellow
                macro_name: (0x81, 0xc8, 0xbe), // Teal
                operator: (0x99, 0xd1, 0xdb),   // Sky
            },
            Self::Macchiato => SyntaxPalette {
                text: (0xca, 0xd3, 0xf5),
                subtext: (0xa5, 0xad, 0xcb),
                comment: (0x6e, 0x73, 0x8d),
                keyword: (0xc6, 0xa0, 0xf6),    // Mauve
                function: (0x8a, 0xad, 0xf4),   // Blue
                string: (0xa6, 0xda, 0x95),     // Green
                number: (0xf5, 0xa9, 0x7f),     // Peach
                type_name: (0xee, 0xd4, 0x9f),  // Yellow
                macro_name: (0x8b, 0xd5, 0xca), // Teal
                operator: (0x91, 0xd7, 0xe3),   // Sky
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SyntaxPalette {
    pub text: (u8, u8, u8),
    pub subtext: (u8, u8, u8),
    pub comment: (u8, u8, u8),
    pub keyword: (u8, u8, u8),
    pub function: (u8, u8, u8),
    pub string: (u8, u8, u8),
    pub number: (u8, u8, u8),
    pub type_name: (u8, u8, u8),
    pub macro_name: (u8, u8, u8),
    pub operator: (u8, u8, u8),
}

/// Token coloré prêt à être projeté dans un modèle Slint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StyledSpan {
    pub text: String,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub bold: bool,
    pub italic: bool,
}

/// Moteur de coloration 100 % Rust basé sur `syntect` (`default-fancy`).
pub struct SyntaxEngine {
    syntax_set: SyntaxSet,
    theme_set: ThemeSet,
}

impl Default for SyntaxEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl SyntaxEngine {
    pub fn new() -> Self {
        let syntax_set = SyntaxSet::load_defaults_newlines();
        let theme_set = ThemeSet::load_defaults();
        // Pré-compiler les grammaires courantes (Rust, TOML) dès l'initialisation
        // afin d'éviter la compilation lazy (~180 ms en debug) au premier rendu.
        if let Some(rs) = syntax_set.find_syntax_by_extension("rs")
            && let Some(theme) = theme_set.themes.get("base16-mocha.dark")
        {
            let mut h = HighlightLines::new(rs, theme);
            let _ = h.highlight_line("fn main() {}\n", &syntax_set);
        }
        Self {
            syntax_set,
            theme_set,
        }
    }

    pub fn detect_language_name(&self, path: Option<&Path>) -> String {
        if let Some(p) = path {
            if p.extension().and_then(|e| e.to_str()) == Some("slint") {
                return "Slint".to_string();
            }
            if p.extension().and_then(|e| e.to_str()) == Some("toml") {
                return "TOML".to_string();
            }
            if let Some(syntax) = self.syntax_set.find_syntax_for_file(p).ok().flatten() {
                return syntax.name.clone();
            }
        }
        "Rust".to_string()
    }

    fn resolve_syntax(&self, path: Option<&Path>) -> &SyntaxReference {
        if let Some(p) = path
            && let Some(ext) = p.extension().and_then(|e| e.to_str())
        {
            match ext {
                "slint" | "rs" => {
                    if let Some(s) = self.syntax_set.find_syntax_by_extension("rs") {
                        return s;
                    }
                }
                "toml" => {
                    if let Some(s) = self
                        .syntax_set
                        .find_syntax_by_extension("toml")
                        .or_else(|| self.syntax_set.find_syntax_by_extension("ini"))
                    {
                        return s;
                    }
                }
                _ => {}
            }
            if let Some(s) = self.syntax_set.find_syntax_by_extension(ext) {
                return s;
            }
        }
        self.syntax_set
            .find_syntax_by_extension("rs")
            .unwrap_or_else(|| self.syntax_set.find_syntax_plain_text())
    }

    fn base_theme(&self, flavor: CatppuccinFlavor) -> &Theme {
        let key = if flavor.is_light() {
            "InspiredGitHub"
        } else {
            "base16-mocha.dark"
        };
        self.theme_set
            .themes
            .get(key)
            .or_else(|| self.theme_set.themes.values().next())
            .expect("Thème syntect par défaut présent")
    }

    /// Mappe les couleurs issues du thème syntect vers les teintes exactes Catppuccin.
    fn map_to_catppuccin(
        style: Style,
        line_trim: &str,
        palette: &SyntaxPalette,
    ) -> (u8, u8, u8, bool, bool) {
        let fg = style.foreground;
        let italic = style.font_style.contains(FontStyle::ITALIC);
        let bold = style.font_style.contains(FontStyle::BOLD);

        if line_trim.starts_with("//") || italic {
            return (
                palette.comment.0,
                palette.comment.1,
                palette.comment.2,
                false,
                true,
            );
        }

        // Classification heuristique douce des teintes base16-mocha / GitHub vers Catppuccin
        let (r, g, b) = (fg.r, fg.g, fg.b);
        let max_c = r.max(g).max(b);
        let min_c = r.min(g).min(b);

        if max_c.abs_diff(min_c) < 18 {
            // Ton neutre : texte ou commentaire
            if (r as u16 + g as u16 + b as u16) / 3 < 135 && !(palette.text.0 < 100) {
                return (
                    palette.comment.0,
                    palette.comment.1,
                    palette.comment.2,
                    false,
                    true,
                );
            }
            return (palette.text.0, palette.text.1, palette.text.2, bold, false);
        }

        let mapped = if r > g && b > g {
            // Violet / Magenta -> Keyword (Mauve)
            palette.keyword
        } else if g > r && g >= b {
            // Vert -> String (Green)
            palette.string
        } else if b > r && b >= g {
            // Bleu / Cyan -> Function ou Macro
            if g > 175 {
                palette.macro_name
            } else {
                palette.function
            }
        } else if r > b && g > 170 {
            // Jaune -> Type (Yellow)
            palette.type_name
        } else if r > g && g >= b {
            // Orange / Rouge -> Number / Const (Peach)
            palette.number
        } else {
            palette.text
        };

        (mapped.0, mapped.1, mapped.2, bold, italic)
    }

    /// Colorie une tranche de lignes visibles de manière fluide.
    /// Pour garder une latence < 2 ms même en fin d'un fichier de 10 Mo, on réchauffe l'état
    /// syntaxique sur un contexte borné de 40 lignes avant `start_line`.
    pub fn highlight_visible_range<F>(
        &self,
        total_lines: usize,
        start_line: usize,
        end_line: usize,
        path: Option<&Path>,
        flavor: CatppuccinFlavor,
        mut get_line: F,
    ) -> Vec<Vec<StyledSpan>>
    where
        F: FnMut(usize) -> String,
    {
        let syntax = self.resolve_syntax(path);
        let theme = self.base_theme(flavor);
        let palette = flavor.syntax_colors();
        let mut highlighter = HighlightLines::new(syntax, theme);

        let warmup_start = start_line.saturating_sub(8);
        for line_idx in warmup_start..start_line.min(total_lines) {
            let mut l = get_line(line_idx);
            l.push('\n');
            let _ = highlighter.highlight_line(&l, &self.syntax_set);
        }

        let mut output = Vec::with_capacity(end_line.saturating_sub(start_line));
        for line_idx in start_line..end_line.min(total_lines) {
            let raw_line = get_line(line_idx);
            let trimmed = raw_line.trim_start();
            // Remplacer les tabulations par 4 espaces pour l'alignement monospace
            let expanded = raw_line.replace('\t', "    ");
            let mut line_with_nl = expanded.clone();
            line_with_nl.push('\n');

            let mut spans = Vec::new();
            match highlighter.highlight_line(&line_with_nl, &self.syntax_set) {
                Ok(ranges) => {
                    for (style, token_str) in ranges {
                        let clean = token_str.trim_end_matches(&['\n', '\r'][..]);
                        if clean.is_empty() {
                            continue;
                        }
                        let (r, g, b, bold, italic) =
                            Self::map_to_catppuccin(style, trimmed, &palette);
                        spans.push(StyledSpan {
                            text: clean.to_string(),
                            r,
                            g,
                            b,
                            bold,
                            italic,
                        });
                    }
                }
                Err(_) => {
                    spans.push(StyledSpan {
                        text: expanded,
                        r: palette.text.0,
                        g: palette.text.1,
                        b: palette.text.2,
                        bold: false,
                        italic: false,
                    });
                }
            }
            output.push(spans);
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_rust_code_across_all_four_catppuccin_flavors() {
        let engine = SyntaxEngine::new();
        let lines = [
            "// Commentaire de test".to_string(),
            "pub fn bonjour(nom: &str) -> usize {".to_string(),
            "    println!(\"Bonjour {}\", nom);".to_string(),
            "    42".to_string(),
            "}".to_string(),
        ];

        for flavor in CatppuccinFlavor::all() {
            let rendered = engine.highlight_visible_range(
                lines.len(),
                0,
                lines.len(),
                Some(Path::new("main.rs")),
                flavor,
                |idx| lines[idx].clone(),
            );
            assert_eq!(rendered.len(), 5);
            assert!(!rendered[1].is_empty());
            let reconstructed: String = rendered[1].iter().map(|s| s.text.as_str()).collect();
            assert_eq!(reconstructed, lines[1]);
        }
    }
}
