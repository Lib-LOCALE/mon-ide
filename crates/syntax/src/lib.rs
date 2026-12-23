use serde::{Deserialize, Serialize};
use std::path::Path;
use std::str::FromStr;
use syntect::highlighting::{
    Color, FontStyle, HighlightState, Highlighter, RangedHighlightIterator, ScopeSelectors,
    StyleModifier, Theme, ThemeItem, ThemeSettings,
};
use syntect::parsing::{ParseState, ScopeStack, SyntaxReference, SyntaxSet};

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

/// Au-delà, une ligne (fichier compressé, données) est affichée sans couleur et coupée.
const LIGNE_MAX: usize = 4_000;

/// État de l'analyse avant une ligne : permet de reprendre la coloration à cet endroit.
#[derive(Debug, Clone)]
pub struct EtatColoration {
    analyse: Option<ParseState>,
    couleurs: HighlightState,
}

impl EtatColoration {
    /// Vrai pour un fichier texte brut (pas de grammaire à analyser).
    pub fn est_brut(&self) -> bool {
        self.analyse.is_none()
    }
}

/// Moteur de coloration 100 % Rust : grammaires `two-face` (Rust, Svelte, TypeScript, TOML…)
/// et un thème construit directement avec les couleurs Catppuccin.
pub struct SyntaxEngine {
    syntax_set: SyntaxSet,
    themes: [Theme; 4],
}

impl Default for SyntaxEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn theme(p: &SyntaxPalette) -> Theme {
    let couleur = |c: (u8, u8, u8)| Color {
        r: c.0,
        g: c.1,
        b: c.2,
        a: 255,
    };
    let regles = [
        ("punctuation", p.subtext, None),
        ("keyword, storage", p.keyword, None),
        ("keyword.operator", p.operator, None),
        ("constant", p.number, None),
        ("string, markup.raw", p.string, None),
        ("constant.character.escape", p.macro_name, None),
        (
            "entity.name.function, support.function, variable.function, entity.name.tag, markup.underline.link",
            p.function,
            None,
        ),
        (
            "support.type.property-name, meta.mapping.key string",
            p.function,
            None,
        ),
        (
            "entity.name.type, entity.name.class, entity.name.struct, entity.name.enum, entity.name.trait, entity.name.impl, support.type, support.class, entity.other.attribute-name",
            p.type_name,
            None,
        ),
        ("support.macro, entity.name.macro", p.macro_name, None),
        ("markup.heading", p.keyword, Some(FontStyle::BOLD)),
        ("markup.bold", p.text, Some(FontStyle::BOLD)),
        (
            "comment, punctuation.definition.comment",
            p.comment,
            Some(FontStyle::ITALIC),
        ),
    ];
    Theme {
        settings: ThemeSettings {
            foreground: Some(couleur(p.text)),
            ..Default::default()
        },
        scopes: regles
            .into_iter()
            .map(|(portee, c, font_style)| ThemeItem {
                scope: ScopeSelectors::from_str(portee).expect("portée de thème valide"),
                style: StyleModifier {
                    foreground: Some(couleur(c)),
                    background: None,
                    font_style,
                },
            })
            .collect(),
        ..Default::default()
    }
}

impl SyntaxEngine {
    pub fn new() -> Self {
        Self {
            syntax_set: two_face::syntax::extra_newlines(),
            themes: CatppuccinFlavor::all().map(|f| theme(&f.syntax_colors())),
        }
    }

    /// Moteur dont la grammaire de `path` est déjà compilée (100 à 200 ms, à faire hors écran).
    pub fn prepare(path: Option<&Path>) -> Self {
        let moteur = Self::new();
        if let Some(texte) = path.and_then(|p| std::fs::read_to_string(p).ok()) {
            let flavor = CatppuccinFlavor::default();
            let mut etat = moteur.etat_initial(path, flavor);
            moteur.colorier(&mut etat, flavor, texte.lines().take(80).map(String::from));
        }
        moteur
    }

    /// Nom du langage affiché. Un type inconnu est du texte, jamais du Rust par défaut.
    pub fn detect_language_name(&self, path: Option<&Path>) -> String {
        if path
            .and_then(|p| p.extension())
            .is_some_and(|e| e == "slint")
        {
            return "Slint".into();
        }
        match self.resolve_syntax(path).name.as_str() {
            "Plain Text" => "Texte".into(),
            nom => nom.into(),
        }
    }

    fn resolve_syntax(&self, path: Option<&Path>) -> &SyntaxReference {
        let nom = path.and_then(|p| p.file_name()).and_then(|n| n.to_str());
        let ext = path.and_then(|p| p.extension()).and_then(|e| e.to_str());
        // Slint n'a pas de grammaire dans `two-face` ; celle de Rust en est la plus proche.
        let ext = ext.map(|e| if e == "slint" { "rs" } else { e });
        nom.into_iter()
            .chain(ext)
            .find_map(|cle| self.syntax_set.find_syntax_by_extension(cle))
            .unwrap_or_else(|| self.syntax_set.find_syntax_plain_text())
    }

    fn theme(&self, flavor: CatppuccinFlavor) -> &Theme {
        let i = CatppuccinFlavor::all().iter().position(|f| *f == flavor);
        &self.themes[i.unwrap_or(0)]
    }

    /// État au tout début d'un fichier.
    pub fn etat_initial(&self, path: Option<&Path>, flavor: CatppuccinFlavor) -> EtatColoration {
        let syntax = self.resolve_syntax(path);
        let analyse = (syntax.name != "Plain Text").then(|| ParseState::new(syntax));
        EtatColoration {
            analyse,
            couleurs: HighlightState::new(&Highlighter::new(self.theme(flavor)), ScopeStack::new()),
        }
    }

    /// Colorie des lignes qui se suivent et fait avancer `etat` jusqu'après la dernière.
    pub fn colorier(
        &self,
        etat: &mut EtatColoration,
        flavor: CatppuccinFlavor,
        lignes: impl Iterator<Item = String>,
    ) -> Vec<Vec<StyledSpan>> {
        let surligneur = Highlighter::new(self.theme(flavor));
        let texte = flavor.syntax_colors().text;
        lignes
            .map(|ligne| {
                let sans_couleur = |text: String| {
                    vec![StyledSpan {
                        text,
                        r: texte.0,
                        g: texte.1,
                        b: texte.2,
                        bold: false,
                        italic: false,
                    }]
                };
                if ligne.len() > LIGNE_MAX {
                    let mut debut: String = ligne.chars().take(LIGNE_MAX).collect();
                    debut.push('…');
                    return sans_couleur(debut.replace('\t', "    "));
                }
                let Some(analyse) = etat.analyse.as_mut() else {
                    return sans_couleur(ligne.replace('\t', "    "));
                };
                let avec_fin = format!("{ligne}\n");
                let Ok(ops) = analyse.parse_line(&avec_fin, &self.syntax_set) else {
                    return sans_couleur(ligne.replace('\t', "    "));
                };
                let mut spans: Vec<StyledSpan> = Vec::new();
                for (style, bout, _) in
                    RangedHighlightIterator::new(&mut etat.couleurs, &ops, &avec_fin, &surligneur)
                {
                    let bout = bout.trim_end_matches('\n');
                    if bout.is_empty() {
                        continue;
                    }
                    let text = bout.replace('\t', "    ");
                    let r = style.foreground.r;
                    let g = style.foreground.g;
                    let b = style.foreground.b;
                    let bold = style.font_style.contains(FontStyle::BOLD);
                    let italic = style.font_style.contains(FontStyle::ITALIC);
                    if let Some(dernier) = spans.last_mut()
                        && ((
                            dernier.r,
                            dernier.g,
                            dernier.b,
                            dernier.bold,
                            dernier.italic,
                        ) == (r, g, b, bold, italic)
                            || text.bytes().all(|c| c == b' '))
                    {
                        dernier.text.push_str(&text);
                        continue;
                    }
                    spans.push(StyledSpan {
                        text,
                        r,
                        g,
                        b,
                        bold,
                        italic,
                    });
                }
                spans
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn colorier(nom: &str, texte: &str, flavor: CatppuccinFlavor) -> Vec<Vec<StyledSpan>> {
        let moteur = SyntaxEngine::new();
        let mut etat = moteur.etat_initial(Some(Path::new(nom)), flavor);
        moteur.colorier(&mut etat, flavor, texte.lines().map(String::from))
    }

    fn couleur_de(lignes: &[Vec<StyledSpan>], mot: &str) -> (u8, u8, u8) {
        let s = lignes
            .iter()
            .flatten()
            .find(|s| s.text.contains(mot))
            .unwrap_or_else(|| panic!("« {mot} » absent de {lignes:?}"));
        (s.r, s.g, s.b)
    }

    #[test]
    fn rust_garde_son_texte_et_prend_les_couleurs_du_theme() {
        let source = "// note\npub fn bonjour() -> usize {\n    println!(\"Salut\"); 42\n}";
        for flavor in CatppuccinFlavor::all() {
            let p = flavor.syntax_colors();
            let lignes = colorier("main.rs", source, flavor);
            for (rendu, attendu) in lignes.iter().zip(source.lines()) {
                let texte: String = rendu.iter().map(|s| s.text.as_str()).collect();
                assert_eq!(texte, attendu);
            }
            assert_eq!(couleur_de(&lignes, "note"), p.comment);
            assert_eq!(couleur_de(&lignes, "bonjour"), p.function);
            assert_eq!(couleur_de(&lignes, "Salut"), p.string);
            assert_eq!(couleur_de(&lignes, "42"), p.number);
        }
    }

    #[test]
    fn les_langages_de_nos_projets_sont_reconnus() {
        let moteur = SyntaxEngine::new();
        for (fichier, langage) in [
            ("App.svelte", "Svelte"),
            ("a.ts", "TypeScript"),
            ("Cargo.toml", "TOML"),
            ("a.slint", "Slint"),
            ("LISEZMOI.inconnu", "Texte"),
        ] {
            assert_eq!(
                moteur.detect_language_name(Some(Path::new(fichier))),
                langage
            );
        }
        assert_eq!(moteur.detect_language_name(None), "Texte");
    }

    #[test]
    fn une_ligne_geante_est_coupee() {
        let lignes = colorier("a.js", &"x".repeat(100_000), CatppuccinFlavor::Mocha);
        assert_eq!(lignes[0][0].text.chars().count(), LIGNE_MAX + 1);
    }

    #[test]
    fn les_spans_adjacents_et_espaces_sont_fusionnes() {
        let source = "pub fn calculer_valeur(x: usize, y: usize) -> usize { x + y }";
        let lignes = colorier("a.rs", source, CatppuccinFlavor::Mocha);
        let spans = &lignes[0];
        let reconstruit: String = spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(reconstruit, source);
        for paire in spans.windows(2) {
            let a = &paire[0];
            let b = &paire[1];
            assert_ne!(
                (a.r, a.g, a.b, a.bold, a.italic),
                (b.r, b.g, b.b, b.bold, b.italic),
                "deux spans consécutifs ont le même style : {a:?} / {b:?}"
            );
            assert!(
                !b.text.bytes().all(|c| c == b' '),
                "un span d'espaces n'a pas été fusionné dans le précédent : {a:?} / {b:?}"
            );
        }
    }
}
