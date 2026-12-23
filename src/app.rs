//! État de l'application : documents ouverts, projet, et ce que l'écran en montre.

use crate::rendu::Fonte;
use crate::{MainWindow, UiEditorLine, UiFileEntry, UiMiette, UiPaletteItem};
use editor_core::{Position, TextBuffer};
use editor_view::EditorViewport;
use search::{default_commands, fuzzy_filter};
use settings::IdeSettings;
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Instant, SystemTime};
use syntax::{CatppuccinFlavor, StyledSpan, SyntaxEngine};
use terminal::TerminalSession;
use workspace::{Cible, ProjectWorkspace};

const RESULTATS: usize = 10;

/// Lignes déjà dessinées, valables pour une version du texte et un thème.
#[derive(Default)]
struct Images {
    version: u64,
    flavor: Option<CatppuccinFlavor>,
    provisoire: bool,
    lignes: HashMap<usize, (Image, SharedString)>,
    /// Numéros par (ligne, ligne active).
    numeros: HashMap<(usize, bool), Image>,
}

pub struct Document {
    pub buffer: TextBuffer,
    pub viewport: EditorViewport,
    pub premiere_colonne: usize,
    /// Date du fichier quand on l'a lu, pour voir s'il change ailleurs.
    date: Option<SystemTime>,
    lignes: Rc<VecModel<UiEditorLine>>,
    images: RefCell<Images>,
}

fn date_de(chemin: Option<&Path>) -> Option<SystemTime> {
    std::fs::metadata(chemin?).ok()?.modified().ok()
}

impl Document {
    fn new(buffer: TextBuffer) -> Self {
        Self {
            date: date_de(buffer.path()),
            buffer,
            viewport: EditorViewport::default(),
            premiere_colonne: 0,
            lignes: Rc::default(),
            images: RefCell::default(),
        }
    }

    fn change_ailleurs(&self) -> bool {
        let date = date_de(self.buffer.path());
        date.is_some() && date != self.date
    }

    pub fn suivre_curseur(&mut self, colonnes: usize) {
        let curseur = self.buffer.cursor();
        let total = self.buffer.line_count();
        self.viewport.ensure_cursor_visible(curseur, total);
        let colonne = self.buffer.colonne_affichee(curseur.line, curseur.column);
        let marge = 4.min(colonnes / 4);
        if colonne < self.premiere_colonne + marge {
            self.premiere_colonne = colonne.saturating_sub(marge);
        } else if colonne + marge > self.premiere_colonne + colonnes {
            self.premiere_colonne = colonne + marge - colonnes;
        }
    }
}

pub struct IdeApp {
    pub workspace: ProjectWorkspace,
    pub syntax: Option<SyntaxEngine>,
    pub settings: IdeSettings,
    pub flavor: CatppuccinFlavor,
    pub documents: Vec<Document>,
    pub actif: usize,
    pub lignes_visibles: usize,
    pub colonnes_visibles: usize,
    /// Rappelle l'affichage tant que la coloration n'est pas finie.
    pub relance: Rc<slint::Timer>,
    pub terminal: TerminalSession,
    /// Début de l'ouverture en cours, jusqu'à son affichage.
    pub ouverture: Option<Instant>,
    ouverts: HashSet<String>,
    fonte: RefCell<Fonte>,
    palette: Vec<(String, String, String)>,
}

impl IdeApp {
    pub fn new(cible: &Cible, debut: Instant) -> Self {
        // Les fichiers du projet et la coloration sont lus en arrière-plan.
        let settings = IdeSettings::load();
        let mut app = Self {
            workspace: ProjectWorkspace::vide(&cible.racine),
            syntax: None,
            flavor: CatppuccinFlavor::from_id(&settings.theme),
            settings,
            documents: Vec::new(),
            actif: 0,
            lignes_visibles: 40,
            colonnes_visibles: 100,
            relance: Rc::default(),
            terminal: TerminalSession::new(),
            ouverture: Some(debut),
            ouverts: HashSet::new(),
            fonte: RefCell::new(Fonte::new()),
            palette: Vec::new(),
        };
        if cible
            .fichier_a_montrer()
            .is_none_or(|f| app.lire(&f).is_err())
        {
            app.ajouter(TextBuffer::new());
        }
        if let Some(ligne) = cible.ligne {
            app.aller_a_la_ligne(ligne);
        }
        app
    }

    pub fn ajouter(&mut self, buffer: TextBuffer) {
        let mut doc = Document::new(buffer);
        doc.viewport.visible_line_count = self.lignes_visibles;
        // Une page vide jamais utilisée laisse sa place.
        self.documents
            .retain(|d| d.buffer.path().is_some() || d.buffer.is_dirty());
        self.documents.push(doc);
        self.actif = self.documents.len() - 1;
    }

    /// Place le curseur sur une ligne (à partir de 1), au tiers haut de l'écran.
    pub fn aller_a_la_ligne(&mut self, ligne: usize) {
        let tiers = self.lignes_visibles / 3;
        let doc = self.doc_mut();
        let line = ligne.saturating_sub(1);
        doc.buffer.set_cursor(Position { line, column: 0 }, false);
        doc.premiere_colonne = 0;
        let total = doc.buffer.line_count();
        let line = doc.buffer.cursor().line;
        doc.viewport.scroll_to(line.saturating_sub(tiers), total);
    }

    pub fn doc(&self) -> &Document {
        &self.documents[self.actif]
    }

    pub fn doc_mut(&mut self) -> &mut Document {
        &mut self.documents[self.actif]
    }

    pub fn suivre_curseur(&mut self) {
        let colonnes = self.colonnes_visibles;
        self.doc_mut().suivre_curseur(colonnes);
    }

    pub fn set_flavor(&mut self, flavor: CatppuccinFlavor) {
        self.flavor = flavor;
        self.settings.theme = flavor.id().to_string();
        let _ = self.settings.save();
    }

    fn lire(&mut self, chemin: &Path) -> std::io::Result<()> {
        let connu = self
            .documents
            .iter()
            .position(|d| d.buffer.path() == Some(chemin));
        match connu {
            Some(i) => {
                self.actif = i;
                self.relire_si_change();
            }
            None => self.ajouter(TextBuffer::from_file(chemin)?),
        }
        self.montrer_dossiers(chemin);
        Ok(())
    }

    /// Relit le fichier affiché s'il a changé sur le disque et n'a pas été modifié ici.
    pub fn relire_si_change(&mut self) -> bool {
        let doc = self.doc();
        if doc.buffer.is_dirty() || !doc.change_ailleurs() {
            return false;
        }
        let Some(Ok(buffer)) = doc.buffer.path().map(TextBuffer::from_file) else {
            return false;
        };
        let mut neuf = Document::new(buffer);
        neuf.buffer.set_cursor(doc.buffer.cursor(), false);
        neuf.viewport.visible_line_count = self.lignes_visibles;
        neuf.viewport
            .scroll_to(doc.viewport.first_visible_line, neuf.buffer.line_count());
        neuf.premiere_colonne = doc.premiere_colonne;
        *self.doc_mut() = neuf;
        true
    }

    /// Déplie les dossiers qui mènent à `chemin`.
    pub fn montrer_dossiers(&mut self, chemin: &Path) {
        self.ouverts.extend(self.workspace.dossiers_de(chemin));
    }

    pub fn basculer_dossier(&mut self, dossier: &str) {
        if !self.ouverts.remove(dossier) {
            self.ouverts.insert(dossier.to_string());
        }
    }

    pub fn deplier(&mut self, dossier: &str) {
        self.montrer_dossiers(&self.workspace.root().join(dossier));
        self.ouverts.insert(dossier.to_string());
    }

    /// Ouvre un fichier ; en cas d'échec, dit pourquoi en bas de l'écran.
    pub fn ouvrir(&mut self, chemin: &Path, ui: &MainWindow) -> bool {
        self.ouverture = Some(Instant::now());
        let Err(erreur) = self.lire(chemin) else {
            ui.set_en_edition(self.doc().buffer.is_dirty());
            ui.set_trouvailles("".into());
            return true;
        };
        self.ouverture = None;
        let nom = chemin.file_name().unwrap_or_default().to_string_lossy();
        ui.set_status_message(
            match erreur.kind() {
                ErrorKind::InvalidData => format!("{nom} n'est pas un fichier texte"),
                ErrorKind::NotFound => format!("{nom} n'existe plus"),
                _ => format!("Impossible d'ouvrir {nom} : {erreur}"),
            }
            .into(),
        );
        false
    }

    /// Change de projet. Vrai s'il faut lire ses fichiers.
    pub fn changer_projet(&mut self, racine: &Path) -> bool {
        if racine.starts_with(self.workspace.root()) {
            return false;
        }
        self.workspace = ProjectWorkspace::vide(racine);
        self.ouverts.clear();
        true
    }

    pub fn nouveau(&mut self, ui: &MainWindow) {
        self.ajouter(TextBuffer::new());
        ui.set_en_edition(true);
        ui.set_status_message("".into());
    }

    pub fn enregistrer(&mut self, ui: &MainWindow) -> bool {
        let racine = self.workspace.root().to_path_buf();
        let doc = self.doc_mut();
        if doc.buffer.path().is_none() {
            doc.buffer.set_path(Some(nom_libre(&racine)));
        } else if doc.change_ailleurs() {
            // Un second appui confirme l'écrasement.
            doc.date = date_de(doc.buffer.path());
            ui.set_status_message(
                "Ce fichier a changé ailleurs. Enregistrer encore pour garder cette version".into(),
            );
            return false;
        }
        let resultat = doc.buffer.save();
        doc.date = date_de(doc.buffer.path());
        let message = match &resultat {
            Ok(()) => format!("{} enregistré", doc.buffer.title()),
            Err(e) => format!("Impossible d'enregistrer : {e}"),
        };
        ui.set_status_message(message.into());
        resultat.is_ok()
    }

    /// Documents modifiés et pas encore enregistrés.
    pub fn a_enregistrer(&self) -> Vec<usize> {
        (0..self.documents.len())
            .filter(|i| self.documents[*i].buffer.is_dirty())
            .collect()
    }

    pub fn zoomer(&mut self, delta: i32) {
        self.settings.font_size = (self.settings.font_size as i32 + delta).clamp(10, 28) as u32;
        let _ = self.settings.save();
    }

    /// Va au résultat suivant ; `sur_place` garde celui sous le curseur (frappe en cours).
    pub fn chercher(&mut self, ui: &MainWindow, sur_place: bool) {
        let mot = ui.get_find_query();
        let doc = self.doc_mut();
        let trouves = doc.buffer.find_all(&mot, false);
        let (debut, fin) = doc.buffer.selection().ordered();
        let depuis = if sur_place { debut } else { fin };
        let rang = trouves.iter().position(|(d, _)| *d >= depuis).unwrap_or(0);
        ui.set_trouvailles(match trouves.len() {
            _ if mot.is_empty() => "".into(),
            0 => "0".into(),
            n => format!("{}/{n}", rang + 1).into(),
        });
        if let Some((d, f)) = trouves.get(rang) {
            doc.buffer.set_cursor(*d, false);
            doc.buffer.set_cursor(*f, true);
            self.suivre_curseur();
        }
        self.refresh_editor(ui);
    }

    pub fn ouvrir_palette(&mut self, fichiers: bool, ui: &MainWindow) {
        self.palette = if fichiers {
            self.workspace
                .files_only()
                .into_iter()
                .map(|f| {
                    let dossier = f.rel_path.strip_suffix(&f.name).unwrap_or_default();
                    (
                        f.path.to_string_lossy().into_owned(),
                        f.name.clone(),
                        dossier.trim_end_matches(['/', '\\']).to_string(),
                    )
                })
                .collect()
        } else {
            default_commands()
        };
        ui.set_palette_files_mode(fichiers);
        ui.set_palette_query("".into());
        ui.set_show_palette(true);
        self.filtrer_palette("", ui);
    }

    pub fn filtrer_palette(&self, mot: &str, ui: &MainWindow) {
        let limite = if ui.get_palette_files_mode() {
            RESULTATS
        } else {
            self.palette.len().min(RESULTATS)
        };
        let lignes: Vec<UiPaletteItem> = fuzzy_filter(mot, &self.palette, limite)
            .into_iter()
            .map(|i| UiPaletteItem {
                label: i.label.into(),
                detail: i.detail.into(),
            })
            .collect();
        ui.set_palette_items(ModelRc::new(VecModel::from(lignes)));
        ui.set_palette_selected(0);
    }

    pub fn choisir_dans_palette(&mut self, rang: usize, ui: &MainWindow) {
        let mot = ui.get_palette_query();
        let Some(choix) = fuzzy_filter(&mot, &self.palette, RESULTATS)
            .into_iter()
            .nth(rang)
        else {
            return;
        };
        ui.set_show_palette(false);
        match choix.id.as_str() {
            "cmd:quick_open" => return self.ouvrir_palette(true, ui),
            "cmd:find" => ui.invoke_ouvrir_recherche(),
            "cmd:edit" => ui.set_en_edition(!ui.get_en_edition()),
            "cmd:save" => {
                self.enregistrer(ui);
            }
            "cmd:new" => self.nouveau(ui),
            "cmd:toggle_sidebar" => ui.set_show_sidebar(!ui.get_show_sidebar()),
            "cmd:toggle_terminal" => ui.set_show_terminal(!ui.get_show_terminal()),
            "cmd:zoom_in" => self.zoomer(1),
            "cmd:zoom_out" => self.zoomer(-1),
            "cmd:about" => ui.set_show_about(true),
            autre => match autre.strip_prefix("cmd:theme_") {
                Some(theme) => self.set_flavor(CatppuccinFlavor::from_id(theme)),
                None => {
                    self.ouvrir(Path::new(autre), ui);
                }
            },
        }
        self.refresh_ui(ui);
    }

    /// Chemin rapide : curseur, sélection, défilement, frappe. Ne touche ni aux fichiers ni au
    /// reste de l'écran, et ne redessine que les lignes nouvelles.
    pub fn refresh_editor(&self, ui: &MainWindow) {
        let doc = self.doc();
        let sale = doc.buffer.is_dirty();
        if ui.get_active_file_dirty() != sale {
            ui.set_active_file_dirty(sale);
            self.refresh_sidebar(ui);
        }

        let echelle = ui.window().scale_factor();
        let mut fonte = self.fonte.borrow_mut();
        if fonte.regler(self.settings.font_size, echelle) {
            for d in &self.documents {
                d.images.take();
            }
        }
        ui.set_echelle(echelle);
        ui.set_char_width(fonte.case as f32 / echelle);
        ui.set_line_height(fonte.hauteur as f32 / echelle);

        let visibles =
            doc.viewport
                .build_visible_lines(&doc.buffer, self.syntax.as_ref(), self.flavor);
        let version = doc.buffer.version();
        let provisoire = doc.viewport.coloration_provisoire();
        let mut images = doc.images.borrow_mut();
        let perime =
            images.version != version || images.flavor != Some(self.flavor) || images.provisoire;
        if perime {
            images.lignes.clear();
            if images.flavor != Some(self.flavor) {
                images.numeros.clear();
            }
            images.version = version;
            images.flavor = Some(self.flavor);
        }
        images.provisoire = provisoire;
        if provisoire {
            self.relance.restart();
        }

        let edition = ui.get_en_edition();
        let (premiere, nombre) = (doc.viewport.first_visible_line, visibles.len());
        let rangees: Vec<UiEditorLine> = visibles
            .into_iter()
            .map(|l| {
                let (rendu, texte) = images
                    .lignes
                    .entry(l.line_index)
                    .or_insert_with(|| {
                        let texte: String = l.spans.iter().map(|s| s.text.as_str()).collect();
                        (fonte.ligne(&l.spans), texte.into())
                    })
                    .clone();
                let numero = images
                    .numeros
                    .entry((l.line_index, l.is_active))
                    .or_insert_with(|| {
                        fonte.ligne(&[numero(l.line_number, l.is_active, self.flavor)])
                    })
                    .clone();
                UiEditorLine {
                    line_index: l.line_index as i32,
                    is_active: l.is_active,
                    has_cursor: edition && l.cursor_col.is_some(),
                    cursor_col: l.cursor_col.unwrap_or(0) as i32,
                    has_selection: l.selection_start_col.is_some() && l.selection_end_col.is_some(),
                    sel_start_col: l.selection_start_col.unwrap_or(0) as i32,
                    sel_end_col: l.selection_end_col.unwrap_or(0) as i32,
                    numero,
                    rendu,
                    texte,
                }
            })
            .collect();
        // Garde un écran d'avance de chaque côté, pas tout le fichier.
        let garde = premiere.saturating_sub(nombre)..premiere + 2 * nombre;
        images.lignes.retain(|l, _| garde.contains(l));
        images.numeros.retain(|(l, _), _| garde.contains(l));
        drop(images);

        if doc.lignes.row_count() != rangees.len() {
            doc.lignes.set_vec(rangees);
        } else {
            for (i, neuve) in rangees.into_iter().enumerate() {
                if perime || doc.lignes.row_data(i).as_ref() != Some(&neuve) {
                    doc.lignes.set_row_data(i, neuve);
                }
            }
        }

        ui.set_total_lines(doc.buffer.line_count() as i32);
        ui.set_first_visible_line(premiere as i32);
        ui.set_first_col(doc.premiere_colonne as i32);
        ui.set_visible_capacity(doc.viewport.visible_line_count as i32);

        let curseur = doc.buffer.cursor();
        let selection = doc.buffer.selection();
        ui.set_has_active_selection(!selection.is_empty());
        let (debut, fin) = selection.ordered();
        ui.set_cursor_status(
            if fin.line > debut.line {
                format!("{} lignes sélectionnées", fin.line - debut.line + 1)
            } else {
                format!("Ligne {}, col. {}", curseur.line + 1, curseur.column + 1)
            }
            .into(),
        );
        let vide = doc.buffer.path().is_none() && doc.buffer.len_bytes() == 0 && !edition;
        ui.set_vide(vide);
        ui.set_numero_ligne(if vide {
            "".into()
        } else {
            format!("ligne {}", curseur.line + 1).into()
        });
    }

    pub fn refresh_sidebar(&self, ui: &MainWindow) {
        ui.set_project_name(self.workspace.project_name().into());
        let actif = self.doc().buffer.path();
        let sales: HashSet<&Path> = self
            .a_enregistrer()
            .into_iter()
            .filter_map(|i| self.documents[i].buffer.path())
            .collect();
        let entrees: Vec<UiFileEntry> = self
            .workspace
            .visibles(&self.ouverts)
            .into_iter()
            .map(|i| {
                let e = &self.workspace.entries()[i];
                UiFileEntry {
                    index: i as i32,
                    name: e.name.as_str().into(),
                    depth: e.depth as i32,
                    is_dir: e.is_dir,
                    ouvert: e.is_dir && self.ouverts.contains(&e.rel_path),
                    active: actif == Some(e.path.as_path()),
                    modifie: sales.contains(e.path.as_path()),
                }
            })
            .collect();
        let rang = entrees.iter().position(|e| e.active);
        ui.set_file_entries(ModelRc::new(VecModel::from(entrees)));
        ui.set_montrer_fichier(rang.map_or(-1, |r| r as i32));
    }

    pub fn refresh_console(&self, ui: &MainWindow) {
        let lignes: Vec<SharedString> = self.terminal.lines().iter().map(|l| l.into()).collect();
        ui.set_terminal_lines(ModelRc::new(VecModel::from(lignes)));
    }

    pub fn refresh_ui(&self, ui: &MainWindow) {
        let theme = CatppuccinFlavor::all()
            .iter()
            .position(|f| *f == self.flavor);
        ui.set_theme_flavor(theme.unwrap_or(0) as i32);
        ui.set_font_size_px(self.settings.font_size as i32);

        let doc = self.doc();
        let chemin = doc.buffer.path();
        ui.set_titre(format!("{} · {}", doc.buffer.title(), self.workspace.project_name()).into());
        ui.set_miettes(ModelRc::new(VecModel::from(self.miettes(chemin))));
        ui.set_visible_lines(ModelRc::from(doc.lignes.clone()));
        let langage = self
            .syntax
            .as_ref()
            .map(|s| s.detect_language_name(chemin))
            .unwrap_or_default();
        ui.set_file_language(langage.into());
        self.refresh_sidebar(ui);
        self.refresh_editor(ui);
    }

    fn miettes(&self, chemin: Option<&Path>) -> Vec<UiMiette> {
        let miette = |nom: &str, chemin: &str| UiMiette {
            nom: nom.into(),
            chemin: chemin.into(),
        };
        let mut miettes = vec![miette(&self.workspace.project_name(), "")];
        let dossiers = chemin
            .map(|c| self.workspace.dossiers_de(c))
            .unwrap_or_default();
        // Chemin long : on garde le début et les deux derniers dossiers.
        let caches = if dossiers.len() > 4 {
            1..dossiers.len() - 2
        } else {
            0..0
        };
        for (i, d) in dossiers.iter().enumerate() {
            if !caches.contains(&i) {
                let nom = Path::new(d).file_name().unwrap_or_default();
                miettes.push(miette(&nom.to_string_lossy(), d));
            } else if i == caches.start {
                miettes.push(miette("…", d));
            }
        }
        miettes.push(miette(&self.doc().buffer.title(), ""));
        miettes
    }

    /// Oublie les couleurs provisoires quand la coloration est prête.
    pub fn recevoir_coloration(&mut self, moteur: SyntaxEngine) {
        self.syntax = Some(moteur);
        for doc in &self.documents {
            doc.images.take();
        }
    }
}

fn numero(n: usize, actif: bool, flavor: CatppuccinFlavor) -> StyledSpan {
    let couleurs = flavor.syntax_colors();
    let (r, g, b) = if actif {
        couleurs.keyword
    } else {
        couleurs.comment
    };
    StyledSpan {
        text: n.to_string(),
        r,
        g,
        b,
        bold: actif,
        italic: false,
    }
}

fn nom_libre(racine: &Path) -> PathBuf {
    (1..)
        .map(|n| match n {
            1 => racine.join("nouveau.txt"),
            n => racine.join(format!("nouveau-{n}.txt")),
        })
        .find(|p| !p.exists())
        .expect("suite infinie")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(dossier: &Path, fichier: &str) -> IdeApp {
        let chemin = dossier.join(fichier);
        IdeApp::new(&Cible::lire(&chemin.to_string_lossy()), Instant::now())
    }

    #[test]
    fn un_fichier_change_par_un_agent_est_relu_sans_perdre_nos_modifications() {
        let dossier = std::env::temp_dir().join(format!("mon-ide-app-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).unwrap();
        let chemin = dossier.join("a.txt");
        std::fs::write(&chemin, "avant\n").unwrap();
        let mut app = app(&dossier, "a.txt");
        assert!(!app.relire_si_change());

        let ailleurs = |texte: &str, secondes| {
            std::fs::write(&chemin, texte).unwrap();
            let date = SystemTime::now() + std::time::Duration::from_secs(secondes);
            std::fs::File::options()
                .write(true)
                .open(&chemin)
                .unwrap()
                .set_modified(date)
                .unwrap();
        };
        ailleurs("après\n", 5);
        assert!(app.relire_si_change());
        assert_eq!(app.doc().buffer.text(), "après\n");

        app.doc_mut().buffer.insert_text("moi ");
        ailleurs("encore\n", 10);
        assert!(!app.relire_si_change());
        assert_eq!(app.doc().buffer.text(), "moi après\n");
        assert!(app.doc().change_ailleurs());
        std::fs::remove_dir_all(dossier).unwrap();
    }

    #[test]
    fn le_curseur_reste_visible_sur_une_ligne_longue() {
        let mut doc = Document::new(TextBuffer::from_text(&"x".repeat(300)));
        doc.buffer.set_cursor(
            Position {
                line: 0,
                column: 250,
            },
            false,
        );
        doc.suivre_curseur(80);
        assert!((171..=250).contains(&doc.premiere_colonne));
        doc.buffer
            .set_cursor(Position { line: 0, column: 0 }, false);
        doc.suivre_curseur(80);
        assert_eq!(doc.premiere_colonne, 0);
    }
}
