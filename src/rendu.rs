//! Dessin des lignes de code. Chaque lettre est dessinée une seule fois puis recopiée :
//! une ligne devient une image, bien plus rapide à faire défiler que du texte remis en forme.

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::borrow::Cow;
use std::collections::HashMap;
use swash::scale::{Render, ScaleContext, Source};
use swash::zeno::{Angle, Transform};
use swash::{CacheKey, FontRef};
use syntax::StyledSpan;

struct Police {
    donnees: Cow<'static, [u8]>,
    offset: u32,
    cle: CacheKey,
}

impl Police {
    fn lire(donnees: Cow<'static, [u8]>) -> Option<Self> {
        let f = FontRef::from_index(&donnees, 0)?;
        let (offset, cle) = (f.offset, f.key);
        Some(Self {
            donnees,
            offset,
            cle,
        })
    }

    fn vue(&self) -> FontRef<'_> {
        FontRef {
            data: &self.donnees,
            offset: self.offset,
            key: self.cle,
        }
    }
}

struct Lettre {
    x: i32,
    y: i32,
    largeur: usize,
    couverture: Vec<u8>,
}

pub struct Fonte {
    contexte: ScaleContext,
    normale: Police,
    grasse: Police,
    /// Polices du système pour les signes rares, lues au premier besoin.
    secours: Option<Vec<Police>>,
    lettres: HashMap<(char, bool, bool), Option<Lettre>>,
    corps: f32,
    base: i32,
    /// Taille d'une case, en pixels de l'écran.
    pub case: u32,
    pub hauteur: u32,
}

impl Fonte {
    pub fn new() -> Self {
        let police = |d: &'static [u8]| Police::lire(Cow::Borrowed(d)).expect("police intégrée");
        let mut fonte = Self {
            contexte: ScaleContext::new(),
            normale: police(include_bytes!("../ui/fonts/DejaVuSansMono.ttf")),
            grasse: police(include_bytes!("../ui/fonts/DejaVuSansMono-Bold.ttf")),
            secours: None,
            lettres: HashMap::new(),
            corps: 0.0,
            base: 0,
            case: 1,
            hauteur: 1,
        };
        fonte.regler(14, 1.0);
        fonte
    }

    /// Change la taille du texte. Vrai si les lignes déjà dessinées sont à refaire.
    pub fn regler(&mut self, taille: u32, echelle: f32) -> bool {
        let corps = taille as f32 * echelle;
        if corps == self.corps {
            return false;
        }
        let police = self.normale.vue();
        let mesures = police.metrics(&[]).scale(corps);
        let avance = police
            .glyph_metrics(&[])
            .scale(corps)
            .advance_width(police.charmap().map('0'));
        self.corps = corps;
        self.case = (avance.round() as u32).max(1);
        self.hauteur = ((taille + 8) as f32 * echelle).round() as u32;
        let vide = self.hauteur as f32 - mesures.ascent - mesures.descent;
        self.base = (vide / 2.0 + mesures.ascent).round() as i32;
        self.lettres.clear();
        true
    }

    fn dessiner_lettre(&mut self, c: char, gras: bool, italique: bool) -> Option<Lettre> {
        if c.is_control()
            || c.is_whitespace()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}')
        {
            return None;
        }
        let principale = if gras { &self.grasse } else { &self.normale };
        let connait = |p: &Police| p.vue().charmap().map(c) != 0;
        let police = if connait(principale) {
            principale
        } else {
            self.secours
                .get_or_insert_with(polices_du_systeme)
                .iter()
                .find(|p| connait(p))
                .unwrap_or(principale)
        };
        let vue = police.vue();
        let glyphe = vue.charmap().map(c);
        // Un signe trop large est réduit pour tenir dans sa case.
        let avance = vue
            .glyph_metrics(&[])
            .scale(self.corps)
            .advance_width(glyphe);
        let reduction = (self.case as f32 * 1.1 / avance.max(1.0)).min(1.0);
        let mut trait_ = self
            .contexte
            .builder(vue)
            .size(self.corps * reduction)
            .hint(!italique)
            .build();
        let penche =
            italique.then(|| Transform::skew(Angle::from_degrees(12.0), Angle::from_degrees(0.0)));
        let image = Render::new(&[Source::Outline])
            .transform(penche)
            .render(&mut trait_, glyphe)?;
        Some(Lettre {
            x: image.placement.left,
            y: self.base - image.placement.top,
            largeur: image.placement.width as usize,
            couverture: image.data,
        })
    }

    /// Dessine des morceaux de texte colorés à la suite, une case par caractère.
    pub fn ligne(&mut self, morceaux: &[StyledSpan]) -> Image {
        let utiles: usize = morceaux.iter().map(|s| s.text.chars().count()).sum();
        if utiles == 0 {
            return Image::default();
        }
        // Une case de plus pour ce qui dépasse à droite (italique).
        let largeur = (utiles + 1) * self.case as usize;
        let hauteur = self.hauteur as usize;
        let mut image = SharedPixelBuffer::<Rgba8Pixel>::new(largeur as u32, self.hauteur);
        let pixels = image.make_mut_slice();
        let mut colonne = 0;
        for s in morceaux {
            for c in s.text.chars() {
                let cle = (c, s.bold, s.italic);
                if !self.lettres.contains_key(&cle) {
                    let lettre = self.dessiner_lettre(c, s.bold, s.italic);
                    self.lettres.insert(cle, lettre);
                }
                let depart = (colonne * self.case as usize) as i32;
                colonne += 1;
                let Some(l) = &self.lettres[&cle] else {
                    continue;
                };
                for (rang, bande) in l.couverture.chunks_exact(l.largeur.max(1)).enumerate() {
                    let y = l.y + rang as i32;
                    if y < 0 || y as usize >= hauteur {
                        continue;
                    }
                    for (i, &a) in bande.iter().enumerate() {
                        let x = depart + l.x + i as i32;
                        if a == 0 || x < 0 || x as usize >= largeur {
                            continue;
                        }
                        let p = &mut pixels[y as usize * largeur + x as usize];
                        let (a, reste) = (a as u32, 255 - a as u32);
                        let mele = |neuf: u32, vieux: u8| {
                            ((neuf * a + vieux as u32 * reste + 127) / 255) as u8
                        };
                        *p = Rgba8Pixel {
                            r: mele(s.r as u32, p.r),
                            g: mele(s.g as u32, p.g),
                            b: mele(s.b as u32, p.b),
                            a: mele(255, p.a),
                        };
                    }
                }
            }
        }
        Image::from_rgba8_premultiplied(image)
    }
}

fn polices_du_systeme() -> Vec<Police> {
    #[cfg(windows)]
    let chemins = {
        let dossier = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
        ["seguisym.ttf", "seguiemj.ttf", "msyh.ttc"].map(|f| format!(r"{dossier}\Fonts\{f}"))
    };
    #[cfg(not(windows))]
    let chemins = [
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    ];
    chemins
        .iter()
        .filter_map(|c| Police::lire(Cow::Owned(std::fs::read(c).ok()?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn morceau(text: &str) -> StyledSpan {
        StyledSpan {
            text: text.into(),
            r: 200,
            g: 100,
            b: 50,
            bold: false,
            italic: false,
        }
    }

    #[test]
    fn une_ligne_fait_une_case_par_caractere_et_garde_sa_couleur() {
        let mut fonte = Fonte::new();
        let image = fonte.ligne(&[morceau("fn é"), morceau("→ 🤖")]);
        assert_eq!(image.size().width, 8 * fonte.case);
        assert_eq!(image.size().height, fonte.hauteur);
        let pixels = image.to_rgba8_premultiplied().unwrap();
        let plein = pixels.as_slice().iter().max_by_key(|p| p.a).unwrap();
        assert!(plein.a > 200, "lettres trop pâles");
        assert!(plein.r > plein.g && plein.g > plein.b);
        assert_eq!(fonte.ligne(&[]).size().width, 0);
    }

    #[test]
    fn agrandir_le_texte_agrandit_les_cases() {
        let mut fonte = Fonte::new();
        let (case, hauteur) = (fonte.case, fonte.hauteur);
        assert!(!fonte.regler(14, 1.0));
        assert!(fonte.regler(14, 2.0));
        assert!(fonte.case > case && fonte.hauteur == 2 * hauteur);
    }

    #[test]
    fn dessiner_un_ecran_prend_moins_d_une_image() {
        let mut fonte = Fonte::new();
        let ligne = [morceau(&"let valeur = calcul(42); ".repeat(5))];
        fonte.ligne(&ligne);
        let t = std::time::Instant::now();
        for _ in 0..60 {
            fonte.ligne(&ligne);
        }
        let limite = if cfg!(debug_assertions) { 200 } else { 16 };
        assert!(t.elapsed().as_millis() < limite, "{:?}", t.elapsed());
    }
}
