#[cfg(debug_assertions)]
mod smoke;

use editor_core::{Position, TextBuffer};
use editor_view::EditorViewport;
use lsp_client::LspStatus;
use platform_linux::detect_wayland_environment;
use search::{default_commands, fuzzy_filter};
use settings::IdeSettings;
use slint::winit_030::{
    EventResult, WinitWindowAccessor,
    winit::{
        event::{ElementState, WindowEvent},
        keyboard::{Key as NativeKey, ModifiersState, NamedKey},
    },
};
use slint::{Color, ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use syntax::{CatppuccinFlavor, SyntaxEngine};
use terminal::TerminalSession;
use workspace::ProjectWorkspace;

slint::include_modules!();

struct TokenModelCache {
    buffer_version: u64,
    flavor: Option<CatppuccinFlavor>,
    by_line: HashMap<usize, ModelRc<UiToken>>,
}

struct EditorDocument {
    buffer: TextBuffer,
    viewport: EditorViewport,
    lines_model: Rc<VecModel<UiEditorLine>>,
    token_cache: RefCell<TokenModelCache>,
}

impl EditorDocument {
    fn new(buffer: TextBuffer) -> Self {
        Self {
            buffer,
            viewport: EditorViewport::default(),
            lines_model: Rc::new(VecModel::default()),
            token_cache: RefCell::new(TokenModelCache {
                buffer_version: u64::MAX,
                flavor: None,
                by_line: HashMap::new(),
            }),
        }
    }
}

struct IdeApp {
    workspace: ProjectWorkspace,
    syntax: SyntaxEngine,
    settings: IdeSettings,
    flavor: CatppuccinFlavor,
    documents: Vec<EditorDocument>,
    active_doc: usize,
    terminal: TerminalSession,
    lsp_status: LspStatus,
    palette_candidates: Vec<(String, String, String)>,
}

impl IdeApp {
    fn new(root: PathBuf) -> Self {
        let workspace = ProjectWorkspace::open(&root);
        let syntax = SyntaxEngine::new();
        let settings = IdeSettings::load();
        let flavor = CatppuccinFlavor::from_id(&settings.theme);

        // Charger quelques fichiers de démarrage pertinents du projet
        let mut documents = Vec::new();
        for rel in ["src/main.rs", "crates/editor-core/src/lib.rs", "Cargo.toml"] {
            let full = workspace.root().join(rel);
            if let Ok(buffer) = TextBuffer::from_file(&full) {
                documents.push(EditorDocument::new(buffer));
            }
        }

        if documents.is_empty() {
            let sample = "// Bienvenue dans Mon IDE (Rust + Slint 1.18.1 sur Pop!_OS Wayland)\n\
                          fn main() {\n\
                          \x20   println!(\"Bonjour depuis Catppuccin !\");\n\
                          }\n";
            documents.push(EditorDocument::new(TextBuffer::from_text(sample)));
        }

        Self {
            workspace,
            syntax,
            settings,
            flavor,
            documents,
            active_doc: 0,
            terminal: TerminalSession::new(),
            lsp_status: LspStatus::detect(),
            palette_candidates: Vec::new(),
        }
    }

    fn current_doc(&self) -> &EditorDocument {
        &self.documents[self.active_doc]
    }

    fn current_doc_mut(&mut self) -> &mut EditorDocument {
        &mut self.documents[self.active_doc]
    }

    fn flavor_index(flavor: CatppuccinFlavor) -> i32 {
        match flavor {
            CatppuccinFlavor::Mocha => 0,
            CatppuccinFlavor::Latte => 1,
            CatppuccinFlavor::Frappe => 2,
            CatppuccinFlavor::Macchiato => 3,
        }
    }

    fn set_flavor(&mut self, flavor: CatppuccinFlavor) {
        self.flavor = flavor;
        self.settings.theme = flavor.id().to_string();
        let _ = self.settings.save();
    }

    fn open_path(&mut self, path: &Path) {
        if let Some(existing_idx) = self
            .documents
            .iter()
            .position(|d| d.buffer.path() == Some(path))
        {
            self.active_doc = existing_idx;
            return;
        }
        if let Ok(buffer) = TextBuffer::from_file(path) {
            self.documents.push(EditorDocument::new(buffer));
            self.active_doc = self.documents.len() - 1;
        }
    }

    fn generate_and_open_1mb_benchmark(&mut self, ui: &MainWindow) {
        let t0 = std::time::Instant::now();
        let snippet = concat!(
            "/// Module généré pour le benchmark de performance 1 Mo sur Wayland\n",
            "pub fn calculer_vecteur_catppuccin(entree: &[f64], facteur: f64) -> f64 {\n",
            "    let mut somme = 0.0;\n",
            "    for (indice, valeur) in entree.iter().enumerate() {\n",
            "        somme += (*valeur * facteur) + (indice as f64 * 0.5);\n",
            "    }\n",
            "    somme // Précision vérifiée avec accents français : éèêàùç\n",
            "}\n\n"
        );
        // 3_800 répétitions ~= 34 200 lignes / ~1.08 Mo
        let content = snippet.repeat(3_800);
        let mut buffer = TextBuffer::from_text(&content);
        buffer.set_path(Some(self.workspace.root().join("benchmark_1mo.rs")));
        let gen_ms = t0.elapsed().as_millis();

        let t_edit = std::time::Instant::now();
        buffer.set_cursor(Position { line: 0, column: 0 }, false);
        buffer.insert_text("// [BENCHMARK 1 Mo] Insertion instantanée en tête de Rope !\n");
        let edit_us = t_edit.elapsed().as_micros();

        self.documents.push(EditorDocument::new(buffer));
        self.active_doc = self.documents.len() - 1;

        let msg = format!(
            "Benchmark 1 Mo (34 200 lignes) : Rope chargé en {gen_ms} ms, insertion en tête en {edit_us} µs"
        );
        self.terminal.push_line(format!("⚡ {msg}"));
        ui.set_status_message(msg.into());
    }

    fn prepare_palette(&mut self, files_mode: bool, ui: &MainWindow) {
        if files_mode {
            self.palette_candidates = self
                .workspace
                .files_only()
                .into_iter()
                .map(|f| {
                    (
                        format!("file:{}", f.path.display()),
                        f.rel_path.clone(),
                        f.name.clone(),
                    )
                })
                .collect();
        } else {
            self.palette_candidates = default_commands();
        }
        ui.set_palette_files_mode(files_mode);
        ui.set_palette_query("".into());
        ui.set_palette_selected(0);
        ui.set_show_palette(true);
        self.update_palette_results("", ui);
    }

    fn update_palette_results(&self, query: &str, ui: &MainWindow) {
        let filtered = fuzzy_filter(query, &self.palette_candidates, 10);
        let model: Vec<UiPaletteItem> = filtered
            .into_iter()
            .map(|item| UiPaletteItem {
                id: item.id.into(),
                label: item.label.into(),
                detail: item.detail.into(),
            })
            .collect();
        ui.set_palette_items(ModelRc::new(VecModel::from(model)));
        ui.set_palette_selected(0);
    }

    fn save_current_document(&mut self, ui: &MainWindow) {
        let root = self.workspace.root().to_path_buf();
        let doc = self.current_doc_mut();
        if doc.buffer.path().is_none() {
            let fallback = root.join("nouveau_fichier.rs");
            doc.buffer.set_path(Some(fallback));
        }
        match doc.buffer.save() {
            Ok(()) => {
                let title = doc.buffer.title();
                ui.set_status_message(
                    format!("✓ Le fichier « {title} » est bien enregistré sur l'ordinateur.")
                        .into(),
                );
            }
            Err(e) => {
                ui.set_status_message(format!("Impossible d'enregistrer ce fichier : {e}").into());
            }
        }
    }

    fn adjust_zoom(&mut self, delta: i32, ui: &MainWindow) {
        let current = self.settings.font_size as i32;
        let next = (current + delta).clamp(12, 24) as u32;
        self.settings.font_size = next;
        let _ = self.settings.save();
        // Adapter le nombre de lignes visibles pour éviter tout débordement vertical
        let cap = (410 / (next + 7)).clamp(12, 24) as usize;
        for doc in &mut self.documents {
            doc.viewport.visible_line_count = cap;
        }
        ui.set_font_size_px(next as i32);
        ui.set_status_message(
            format!("Taille du texte réglée à {next} px (utilisez A- ou A+ en haut pour ajuster).")
                .into(),
        );
    }

    fn execute_palette_selection(&mut self, index: usize, ui: &MainWindow) {
        let query = ui.get_palette_query().to_string();
        let filtered = fuzzy_filter(&query, &self.palette_candidates, 10);
        let Some(chosen) = filtered.get(index) else {
            ui.set_show_palette(false);
            return;
        };
        ui.set_show_palette(false);

        if let Some(file_path) = chosen.id.strip_prefix("file:") {
            self.open_path(Path::new(file_path));
            ui.set_status_message(format!("Fichier ouvert : {}", chosen.label).into());
        } else {
            match chosen.id.as_str() {
                "cmd:save" => self.save_current_document(ui),
                "cmd:run" => {
                    ui.set_show_terminal(true);
                    let root = self.workspace.root().to_path_buf();
                    let host = self.settings.host_execution_mode;
                    self.terminal
                        .run_quick_command("cargo check -q", &root, host);
                    ui.set_status_message(
                        "Vérification et lancement du programme en cours…".into(),
                    );
                }
                "cmd:quick_open" => {
                    self.prepare_palette(true, ui);
                    return;
                }
                "cmd:find" => {
                    ui.set_show_find_bar(!ui.get_show_find_bar());
                }
                "cmd:zoom_in" => self.adjust_zoom(1, ui),
                "cmd:zoom_out" => self.adjust_zoom(-1, ui),
                "cmd:toggle_sidebar" => {
                    ui.set_show_sidebar(!ui.get_show_sidebar());
                }
                "cmd:toggle_terminal" => {
                    ui.set_show_terminal(!ui.get_show_terminal());
                }
                "cmd:theme_mocha" => self.set_flavor(CatppuccinFlavor::Mocha),
                "cmd:theme_latte" => self.set_flavor(CatppuccinFlavor::Latte),
                "cmd:theme_frappe" => self.set_flavor(CatppuccinFlavor::Frappe),
                "cmd:theme_macchiato" => self.set_flavor(CatppuccinFlavor::Macchiato),
                "cmd:bench_1mb" => self.generate_and_open_1mb_benchmark(ui),
                "cmd:toggle_host_mode" => {
                    self.settings.host_execution_mode = !self.settings.host_execution_mode;
                }
                _ => {}
            }
        }
        self.refresh_ui(ui);
    }

    /// Chemin rapide (< 0.1 ms) appelé lors du déplacement du curseur, de la sélection
    /// multi-lignes à la souris, du défilement ou de la frappe : ne reconstruit ni l'arbre
    /// de fichiers, ni le terminal, ni les tokens inchangés.
    fn refresh_editor(&self, ui: &MainWindow) {
        let doc = self.current_doc();
        let dirty = doc.buffer.is_dirty();
        if ui.get_active_file_dirty() != dirty {
            ui.set_active_file_dirty(dirty);
            self.refresh_tabs(ui);
        }

        let visible = doc
            .viewport
            .build_visible_lines(&doc.buffer, &self.syntax, self.flavor);

        let version = doc.buffer.version();
        let mut cache = doc.token_cache.borrow_mut();
        let cache_invalidated =
            cache.buffer_version != version || cache.flavor != Some(self.flavor);
        if cache_invalidated {
            cache.buffer_version = version;
            cache.flavor = Some(self.flavor);
            cache.by_line.clear();
        }

        let slint_lines: Vec<UiEditorLine> = visible
            .into_iter()
            .map(|line| {
                let tokens_rc = cache
                    .by_line
                    .entry(line.line_index)
                    .or_insert_with(|| {
                        let tokens: Vec<UiToken> = line
                            .spans
                            .into_iter()
                            .map(|s| UiToken {
                                text: s.text.into(),
                                fg: Color::from_rgb_u8(s.r, s.g, s.b),
                                bold: s.bold,
                                italic: s.italic,
                            })
                            .collect();
                        ModelRc::new(VecModel::from(tokens))
                    })
                    .clone();

                UiEditorLine {
                    line_index: line.line_index as i32,
                    line_number: line.line_number as i32,
                    is_active: line.is_active,
                    has_cursor: line.cursor_col.is_some(),
                    cursor_col: line.cursor_col.unwrap_or(0) as i32,
                    has_selection: line.selection_start_col.is_some()
                        && line.selection_end_col.is_some(),
                    sel_start_col: line.selection_start_col.unwrap_or(0) as i32,
                    sel_end_col: line.selection_end_col.unwrap_or(0) as i32,
                    tokens: tokens_rc,
                }
            })
            .collect();
        drop(cache);

        if doc.lines_model.row_count() != slint_lines.len() {
            doc.lines_model.set_vec(slint_lines);
        } else {
            for (idx, new_row) in slint_lines.into_iter().enumerate() {
                let needs_update = match doc.lines_model.row_data(idx) {
                    Some(old) => {
                        cache_invalidated
                            || old.line_index != new_row.line_index
                            || old.is_active != new_row.is_active
                            || old.has_cursor != new_row.has_cursor
                            || old.cursor_col != new_row.cursor_col
                            || old.has_selection != new_row.has_selection
                            || old.sel_start_col != new_row.sel_start_col
                            || old.sel_end_col != new_row.sel_end_col
                    }
                    None => true,
                };
                if needs_update {
                    doc.lines_model.set_row_data(idx, new_row);
                }
            }
        }

        ui.set_total_lines(doc.buffer.line_count() as i32);
        ui.set_first_visible_line(doc.viewport.first_visible_line as i32);
        ui.set_visible_capacity(doc.viewport.visible_line_count as i32);

        let cur = doc.buffer.cursor();
        let sel = doc.buffer.selection();
        let has_sel = !sel.is_empty();
        ui.set_has_active_selection(has_sel);
        if has_sel {
            let (s_pos, e_pos) = sel.ordered();
            let sel_lines = (e_pos.line.saturating_sub(s_pos.line)) + 1;
            let sel_chars = doc.buffer.selected_text().chars().count();
            let summary = if sel_lines > 1 {
                format!("{sel_lines} lignes sélectionnées ({sel_chars} car.)")
            } else {
                format!("{sel_chars} caractère(s) sélectionné(s)")
            };
            ui.set_selection_summary(summary.clone().into());
            ui.set_cursor_status(
                format!(
                    "Ligne {}, Col {} · {}",
                    cur.line + 1,
                    cur.column + 1,
                    summary
                )
                .into(),
            );
        } else {
            ui.set_selection_summary("".into());
            ui.set_cursor_status(
                format!("Ligne {}, Colonne {}", cur.line + 1, cur.column + 1).into(),
            );
        }

        let bytes = doc.buffer.len_bytes();
        let stats = if bytes >= 1_000_000 {
            format!(
                "{:.2} Mo · {} lignes",
                bytes as f64 / 1_048_576.0,
                doc.buffer.line_count()
            )
        } else if bytes >= 1_024 {
            format!(
                "{:.1} Ko · {} lignes",
                bytes as f64 / 1_024.0,
                doc.buffer.line_count()
            )
        } else {
            format!("{bytes} octets · {} lignes", doc.buffer.line_count())
        };
        ui.set_file_stats(stats.into());
    }

    fn refresh_tabs(&self, ui: &MainWindow) {
        let tabs: Vec<UiTab> = self
            .documents
            .iter()
            .enumerate()
            .map(|(idx, doc)| UiTab {
                title: doc.buffer.title().into(),
                path: doc
                    .buffer
                    .path()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default()
                    .into(),
                dirty: doc.buffer.is_dirty(),
                active: idx == self.active_doc,
            })
            .collect();
        ui.set_tabs(ModelRc::new(VecModel::from(tabs)));
    }

    fn refresh_ui(&self, ui: &MainWindow) {
        ui.set_theme_flavor(Self::flavor_index(self.flavor));
        ui.set_font_size_px(self.settings.font_size.clamp(12, 24) as i32);
        ui.set_theme_name(self.flavor.name().into());
        ui.set_project_name(self.workspace.project_name().into());
        ui.set_git_branch(
            git::read_head_branch(self.workspace.root())
                .unwrap_or_else(|| "main".into())
                .into(),
        );
        ui.set_lsp_status(self.lsp_status.status_label_fr().into());
        ui.set_wayland_status(detect_wayland_environment().into());
        ui.set_host_mode(self.settings.host_execution_mode);
        ui.set_active_file_dirty(self.current_doc().buffer.is_dirty());

        let active_path = self.current_doc().buffer.path().map(|p| p.to_path_buf());

        self.refresh_tabs(ui);

        // Explorateur de fichiers
        let entries: Vec<UiFileEntry> = self
            .workspace
            .entries()
            .iter()
            .map(|e| UiFileEntry {
                name: e.name.clone().into(),
                rel_path: e.rel_path.clone().into(),
                depth: e.depth as i32,
                is_dir: e.is_dir,
                active: active_path.as_deref() == Some(e.path.as_path()),
            })
            .collect();
        ui.set_file_entries(ModelRc::new(VecModel::from(entries)));

        let doc = self.current_doc();
        ui.set_visible_lines(ModelRc::from(doc.lines_model.clone()));
        ui.set_file_language(self.syntax.detect_language_name(doc.buffer.path()).into());
        self.refresh_editor(ui);

        // Compteur de recherche si la barre est ouverte
        if ui.get_show_find_bar() {
            let q = ui.get_find_query().to_string();
            let count = doc.buffer.find_all(&q, false).len();
            ui.set_find_matches_count(count as i32);
        }

        // Terminal
        let term_lines: Vec<SharedString> = self
            .terminal
            .lines()
            .iter()
            .map(|s| SharedString::from(s.as_str()))
            .collect();
        ui.set_terminal_lines(ModelRc::new(VecModel::from(term_lines)));
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .select()?;
    let _ = slint::set_xdg_app_id("io.github.lib_locale.mon_ide");

    let ui = MainWindow::new()?;
    let workspace_root = std::env::args()
        .nth(1)
        .filter(|arg| !arg.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    let app = Rc::new(RefCell::new(IdeApp::new(workspace_root)));
    app.borrow().refresh_ui(&ui);

    // Sélection d'onglet
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_select_tab(move |idx| {
            let ui = weak.unwrap();
            let mut state = app.borrow_mut();
            if (idx as usize) < state.documents.len() {
                state.active_doc = idx as usize;
                state.refresh_ui(&ui);
            }
        });
    }

    // Fermeture d'onglet
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_close_tab(move |idx| {
            let ui = weak.unwrap();
            let mut state = app.borrow_mut();
            let u_idx = idx as usize;
            if state.documents.len() > 1 && u_idx < state.documents.len() {
                state.documents.remove(u_idx);
                if state.active_doc >= state.documents.len() {
                    state.active_doc = state.documents.len() - 1;
                }
                state.refresh_ui(&ui);
            }
        });
    }

    // Nouvel onglet
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_new_tab(move || {
            let ui = weak.unwrap();
            let mut state = app.borrow_mut();
            state
                .documents
                .push(EditorDocument::new(TextBuffer::from_text(
                    "// Nouveau fichier Rust\nfn main() {\n    println!(\"Bonjour !\");\n}\n",
                )));
            state.active_doc = state.documents.len() - 1;
            ui.set_status_message(
                "Nouveau fichier créé — écrivez votre code puis cliquez sur « Enregistrer »."
                    .into(),
            );
            state.refresh_ui(&ui);
        });
    }

    // Enregistrer le fichier actif (bouton de la barre supérieure)
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_save_active_file(move || {
            let ui = weak.unwrap();
            let mut state = app.borrow_mut();
            state.save_current_document(&ui);
            state.refresh_ui(&ui);
        });
    }

    // Annuler / Rétablir en un clic
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_undo_action(move || {
            let ui = weak.unwrap();
            let mut state = app.borrow_mut();
            let doc = state.current_doc_mut();
            if doc.buffer.undo() {
                let cur = doc.buffer.cursor();
                let total = doc.buffer.line_count();
                doc.viewport.ensure_cursor_visible(cur, total);
                ui.set_status_message("Dernière modification annulée.".into());
            } else {
                ui.set_status_message("Rien à annuler dans ce fichier.".into());
            }
            state.refresh_editor(&ui);
        });
    }

    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_redo_action(move || {
            let ui = weak.unwrap();
            let mut state = app.borrow_mut();
            let doc = state.current_doc_mut();
            if doc.buffer.redo() {
                let cur = doc.buffer.cursor();
                let total = doc.buffer.line_count();
                doc.viewport.ensure_cursor_visible(cur, total);
                ui.set_status_message("Modification rétablie.".into());
            } else {
                ui.set_status_message("Rien à rétablir dans ce fichier.".into());
            }
            state.refresh_editor(&ui);
        });
    }

    // Lancer le programme en un clic
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_run_project(move || {
            let ui = weak.unwrap();
            ui.set_show_terminal(true);
            let mut state = app.borrow_mut();
            let root = state.workspace.root().to_path_buf();
            let host = state.settings.host_execution_mode;
            state
                .terminal
                .push_line("▶ Vérification rapide du projet Rust…".to_string());
            state
                .terminal
                .run_quick_command("cargo check -q", &root, host);
            ui.set_status_message(
                "Vérification terminée — consultez le panneau « Résultats & Commandes » en bas."
                    .into(),
            );
            state.refresh_ui(&ui);
        });
    }

    // Ajuster la taille du texte (A- / A+)
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_adjust_font_size(move |delta| {
            let ui = weak.unwrap();
            let mut state = app.borrow_mut();
            state.adjust_zoom(delta, &ui);
            state.refresh_ui(&ui);
        });
    }

    // Effacer le journal du terminal
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_clear_terminal(move || {
            let ui = weak.unwrap();
            let mut state = app.borrow_mut();
            state.terminal.clear();
            state.refresh_ui(&ui);
        });
    }

    // Ouverture d'un fichier depuis l'explorateur
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_open_file_entry(move |idx| {
            let ui = weak.unwrap();
            let mut state = app.borrow_mut();
            if let Some(entry) = state.workspace.entries().get(idx as usize).cloned()
                && !entry.is_dir
            {
                state.open_path(&entry.path);
                ui.set_status_message(format!("Fichier ouvert : {}", entry.rel_path).into());
                state.refresh_ui(&ui);
            }
        });
    }

    // Rafraîchir l'explorateur
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_refresh_workspace(move || {
            let ui = weak.unwrap();
            let mut state = app.borrow_mut();
            state.workspace.refresh();
            state.refresh_ui(&ui);
        });
    }

    let clipboard = Rc::new(RefCell::new(arboard::Clipboard::new().ok()));

    // Clic ou glisser-déposer (sélection multi-lignes) dans l'éditeur
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_editor_line_clicked(move |line, col, extend| {
            let ui = weak.unwrap();
            let mut state = app.borrow_mut();
            let doc = state.current_doc_mut();
            let prev_sel = doc.buffer.selection();
            let prev_cur = doc.buffer.cursor();
            let target_line = line.max(0) as usize;
            if col < 0 {
                // Clic ou glisser dans la gouttière des numéros de ligne : sélectionne des lignes entières
                doc.buffer.select_line(target_line, extend);
            } else {
                doc.buffer.set_cursor(
                    Position {
                        line: target_line,
                        column: col.max(0) as usize,
                    },
                    extend,
                );
            }
            if doc.buffer.selection() != prev_sel || doc.buffer.cursor() != prev_cur {
                state.refresh_editor(&ui);
            }
        });
    }

    // Défilement molette dans l'éditeur
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_editor_scroll(move |delta| {
            let ui = weak.unwrap();
            let mut state = app.borrow_mut();
            let doc = state.current_doc_mut();
            let prev = doc.viewport.first_visible_line;
            let total = doc.buffer.line_count();
            doc.viewport.scroll_by(delta as isize, total);
            if doc.viewport.first_visible_line != prev {
                state.refresh_editor(&ui);
            }
        });
    }

    // Saut direct via la barre de défilement à la souris
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_editor_scroll_to_line(move |line| {
            let ui = weak.unwrap();
            let mut state = app.borrow_mut();
            let doc = state.current_doc_mut();
            let prev = doc.viewport.first_visible_line;
            let total = doc.buffer.line_count();
            doc.viewport.scroll_to(line.max(0) as usize, total);
            if doc.viewport.first_visible_line != prev {
                state.refresh_editor(&ui);
            }
        });
    }

    // Actions contextuelles en 1 clic sur la sélection à la souris (Copier / Couper / Coller / Supprimer / Tout)
    {
        let app = app.clone();
        let cb = clipboard.clone();
        let weak = ui.as_weak();
        ui.on_copy_selection(move || {
            let ui = weak.unwrap();
            let state = app.borrow();
            let selected = state.current_doc().buffer.selected_text();
            if !selected.is_empty() {
                if let Some(clip) = cb.borrow_mut().as_mut() {
                    let _ = clip.set_text(selected);
                }
                ui.set_status_message("Texte sélectionné copié dans le presse-papiers.".into());
            }
        });
    }

    {
        let app = app.clone();
        let cb = clipboard.clone();
        let weak = ui.as_weak();
        ui.on_cut_selection(move || {
            let ui = weak.unwrap();
            let mut state = app.borrow_mut();
            let selected = state.current_doc().buffer.selected_text();
            if !selected.is_empty() {
                if let Some(clip) = cb.borrow_mut().as_mut() {
                    let _ = clip.set_text(selected);
                }
                state.current_doc_mut().buffer.insert_text("");
                ui.set_status_message("Texte sélectionné coupé dans le presse-papiers.".into());
                state.refresh_editor(&ui);
            }
        });
    }

    {
        let app = app.clone();
        let cb = clipboard.clone();
        let weak = ui.as_weak();
        ui.on_paste_clipboard(move || {
            let ui = weak.unwrap();
            if let Some(clip) = cb.borrow_mut().as_mut()
                && let Ok(text) = clip.get_text()
            {
                let mut state = app.borrow_mut();
                let doc = state.current_doc_mut();
                doc.buffer.insert_text(&text);
                let cur = doc.buffer.cursor();
                let total = doc.buffer.line_count();
                doc.viewport.ensure_cursor_visible(cur, total);
                ui.set_status_message("Texte collé depuis le presse-papiers.".into());
                state.refresh_editor(&ui);
            }
        });
    }

    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_delete_selection(move || {
            let ui = weak.unwrap();
            let mut state = app.borrow_mut();
            state.current_doc_mut().buffer.delete_backward();
            ui.set_status_message(
                "Lignes sélectionnées supprimées (cliquez sur « Annuler » pour les retrouver)."
                    .into(),
            );
            state.refresh_editor(&ui);
        });
    }

    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_select_all_text(move || {
            let ui = weak.unwrap();
            let mut state = app.borrow_mut();
            state.current_doc_mut().buffer.select_all();
            ui.set_status_message("Tout le fichier est sélectionné.".into());
            state.refresh_editor(&ui);
        });
    }

    // Cycle des 4 thèmes Catppuccin
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_cycle_theme(move || {
            let ui = weak.unwrap();
            let mut state = app.borrow_mut();
            let next = match state.flavor {
                CatppuccinFlavor::Mocha => CatppuccinFlavor::Latte,
                CatppuccinFlavor::Latte => CatppuccinFlavor::Frappe,
                CatppuccinFlavor::Frappe => CatppuccinFlavor::Macchiato,
                CatppuccinFlavor::Macchiato => CatppuccinFlavor::Mocha,
            };
            state.set_flavor(next);
            ui.set_status_message(format!("Thème appliqué : {}", next.name()).into());
            state.refresh_ui(&ui);
        });
    }

    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_set_theme_flavor(move |idx| {
            let ui = weak.unwrap();
            let mut state = app.borrow_mut();
            let flavor = match idx {
                1 => CatppuccinFlavor::Latte,
                2 => CatppuccinFlavor::Frappe,
                3 => CatppuccinFlavor::Macchiato,
                _ => CatppuccinFlavor::Mocha,
            };
            state.set_flavor(flavor);
            state.refresh_ui(&ui);
        });
    }

    // Palette de commandes et Sélecteur Nucleo
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_open_command_palette(move |files_mode| {
            let ui = weak.unwrap();
            app.borrow_mut().prepare_palette(files_mode, &ui);
        });
    }

    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_update_palette_query(move |query| {
            let ui = weak.unwrap();
            app.borrow().update_palette_results(&query, &ui);
        });
    }

    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_execute_palette_item(move |idx| {
            let ui = weak.unwrap();
            app.borrow_mut()
                .execute_palette_selection(idx.max(0) as usize, &ui);
        });
    }

    // Recherche / Remplacement
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_find_next(move || {
            let ui = weak.unwrap();
            let query = ui.get_find_query().to_string();
            let mut state = app.borrow_mut();
            let doc = state.current_doc_mut();
            let matches = doc.buffer.find_all(&query, false);
            if !matches.is_empty() {
                let cur = doc.buffer.cursor();
                let next = matches
                    .iter()
                    .find(|(start, _)| *start > cur)
                    .or_else(|| matches.first())
                    .copied();
                if let Some((start, end)) = next {
                    doc.buffer.set_cursor(start, false);
                    doc.buffer.set_cursor(end, true);
                    let total = doc.buffer.line_count();
                    doc.viewport.ensure_cursor_visible(end, total);
                }
            }
            state.refresh_ui(&ui);
        });
    }

    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_replace_next(move || {
            let ui = weak.unwrap();
            let needle = ui.get_find_query().to_string();
            let repl = ui.get_replace_query().to_string();
            let mut state = app.borrow_mut();
            let doc = state.current_doc_mut();
            if doc.buffer.replace_next(&needle, &repl, false) {
                let cur = doc.buffer.cursor();
                let total = doc.buffer.line_count();
                doc.viewport.ensure_cursor_visible(cur, total);
            }
            state.refresh_ui(&ui);
        });
    }

    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_replace_all(move || {
            let ui = weak.unwrap();
            let needle = ui.get_find_query().to_string();
            let repl = ui.get_replace_query().to_string();
            let mut state = app.borrow_mut();
            let count = state
                .current_doc_mut()
                .buffer
                .replace_all(&needle, &repl, false);
            ui.set_status_message(format!("{count} occurrence(s) remplacée(s).").into());
            state.refresh_ui(&ui);
        });
    }

    // Exécution Terminal & Mode Hôte Flatpak
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_execute_terminal_command(move |cmd| {
            let ui = weak.unwrap();
            let mut state = app.borrow_mut();
            let root = state.workspace.root().to_path_buf();
            let host = state.settings.host_execution_mode;
            state.terminal.run_quick_command(&cmd, &root, host);
            state.refresh_ui(&ui);
        });
    }

    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_toggle_host_mode(move || {
            let ui = weak.unwrap();
            let mut state = app.borrow_mut();
            state.settings.host_execution_mode = !state.settings.host_execution_mode;
            let mode_str = if state.settings.host_execution_mode {
                "Système Hôte Pop!_OS (flatpak-spawn --host)"
            } else {
                "Sandbox Flatpak isolé"
            };
            state
                .terminal
                .push_line(format!("Basculé vers le mode d'exécution : {mode_str}"));
            state.refresh_ui(&ui);
        });
    }

    // Benchmark 1 Mo en un clic
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_run_1mb_benchmark(move || {
            let ui = weak.unwrap();
            let mut state = app.borrow_mut();
            state.generate_and_open_1mb_benchmark(&ui);
            state.refresh_ui(&ui);
        });
    }

    // Gestion native du clavier via Winit (raccourcis IDE + édition directe dans le buffer Ropey)
    let state = app.clone();
    let weak = ui.as_weak();
    let mut modifiers = ModifiersState::empty();

    ui.window().on_winit_window_event(move |_, event| {
        if let WindowEvent::ModifiersChanged(m) = event {
            modifiers = m.state();
        }
        let WindowEvent::KeyboardInput { event, .. } = event else {
            return EventResult::Propagate;
        };
        if event.state != ElementState::Pressed {
            return EventResult::Propagate;
        }

        let Some(ui) = weak.upgrade() else {
            return EventResult::Propagate;
        };

        let ctrl = modifiers.control_key() || modifiers.super_key();
        let shift = modifiers.shift_key();
        let alt = modifiers.alt_key();

        // Échap ferme les panneaux modaux (Palette, Recherche, À propos)
        if event.logical_key == NativeKey::Named(NamedKey::Escape) {
            if ui.get_show_palette() {
                ui.set_show_palette(false);
                return EventResult::PreventDefault;
            }
            if ui.get_show_find_bar() {
                ui.set_show_find_bar(false);
                return EventResult::PreventDefault;
            }
            if ui.get_show_about() {
                ui.set_show_about(false);
                return EventResult::PreventDefault;
            }
        }

        // Raccourcis globaux Ctrl+...
        if ctrl
            && !alt
            && let NativeKey::Character(ref ch) = event.logical_key
        {
            match ch.to_lowercase().as_str() {
                "p" => {
                    state.borrow_mut().prepare_palette(!shift, &ui);
                    return EventResult::PreventDefault;
                }
                "s" => {
                    let mut app = state.borrow_mut();
                    app.save_current_document(&ui);
                    app.refresh_ui(&ui);
                    return EventResult::PreventDefault;
                }
                "+" | "=" => {
                    let mut app = state.borrow_mut();
                    app.adjust_zoom(1, &ui);
                    app.refresh_ui(&ui);
                    return EventResult::PreventDefault;
                }
                "-" => {
                    let mut app = state.borrow_mut();
                    app.adjust_zoom(-1, &ui);
                    app.refresh_ui(&ui);
                    return EventResult::PreventDefault;
                }
                "f" => {
                    ui.set_show_find_bar(!ui.get_show_find_bar());
                    state.borrow().refresh_ui(&ui);
                    return EventResult::PreventDefault;
                }
                "b" => {
                    if shift {
                        let mut app = state.borrow_mut();
                        app.generate_and_open_1mb_benchmark(&ui);
                        app.refresh_ui(&ui);
                    } else {
                        ui.set_show_sidebar(!ui.get_show_sidebar());
                    }
                    return EventResult::PreventDefault;
                }
                "z" => {
                    let mut app = state.borrow_mut();
                    let doc = app.current_doc_mut();
                    if shift {
                        doc.buffer.redo();
                    } else {
                        doc.buffer.undo();
                    }
                    let cur = doc.buffer.cursor();
                    let total = doc.buffer.line_count();
                    doc.viewport.ensure_cursor_visible(cur, total);
                    app.refresh_editor(&ui);
                    return EventResult::PreventDefault;
                }
                "y" => {
                    let mut app = state.borrow_mut();
                    let doc = app.current_doc_mut();
                    doc.buffer.redo();
                    let cur = doc.buffer.cursor();
                    let total = doc.buffer.line_count();
                    doc.viewport.ensure_cursor_visible(cur, total);
                    app.refresh_editor(&ui);
                    return EventResult::PreventDefault;
                }
                "a" => {
                    let mut app = state.borrow_mut();
                    app.current_doc_mut().buffer.select_all();
                    app.refresh_editor(&ui);
                    return EventResult::PreventDefault;
                }
                "c" => {
                    let app = state.borrow();
                    let selected = app.current_doc().buffer.selected_text();
                    if !selected.is_empty()
                        && let Some(cb) = clipboard.borrow_mut().as_mut()
                    {
                        let _ = cb.set_text(selected);
                    }
                    return EventResult::PreventDefault;
                }
                "x" => {
                    let mut app = state.borrow_mut();
                    let selected = app.current_doc().buffer.selected_text();
                    if !selected.is_empty() {
                        if let Some(cb) = clipboard.borrow_mut().as_mut() {
                            let _ = cb.set_text(selected);
                        }
                        app.current_doc_mut().buffer.insert_text("");
                        app.refresh_editor(&ui);
                    }
                    return EventResult::PreventDefault;
                }
                "v" => {
                    if let Some(cb) = clipboard.borrow_mut().as_mut()
                        && let Ok(text) = cb.get_text()
                    {
                        let mut app = state.borrow_mut();
                        let doc = app.current_doc_mut();
                        doc.buffer.insert_text(&text);
                        let cur = doc.buffer.cursor();
                        let total = doc.buffer.line_count();
                        doc.viewport.ensure_cursor_visible(cur, total);
                        app.refresh_editor(&ui);
                    }
                    return EventResult::PreventDefault;
                }
                _ => {}
            }
        }

        // Si la palette ou la barre de recherche est active, laisser les TextInput Slint gérer la frappe
        if ui.get_show_palette() || ui.get_show_find_bar() {
            return EventResult::Propagate;
        }

        // Navigation et saisie directe dans le buffer Ropey de l'éditeur
        let mut app = state.borrow_mut();
        let doc = app.current_doc_mut();
        let mut handled = true;

        match &event.logical_key {
            NativeKey::Named(NamedKey::ArrowLeft) => doc.buffer.move_left(shift),
            NativeKey::Named(NamedKey::ArrowRight) => doc.buffer.move_right(shift),
            NativeKey::Named(NamedKey::ArrowUp) => doc.buffer.move_up(shift),
            NativeKey::Named(NamedKey::ArrowDown) => doc.buffer.move_down(shift),
            NativeKey::Named(NamedKey::Home) => doc.buffer.move_home(shift),
            NativeKey::Named(NamedKey::End) => doc.buffer.move_end(shift),
            NativeKey::Named(NamedKey::PageUp) => {
                let page = doc.viewport.visible_line_count;
                doc.buffer.move_page_up(page, shift);
            }
            NativeKey::Named(NamedKey::PageDown) => {
                let page = doc.viewport.visible_line_count;
                doc.buffer.move_page_down(page, shift);
            }
            NativeKey::Named(NamedKey::Backspace) => doc.buffer.delete_backward(),
            NativeKey::Named(NamedKey::Delete) => doc.buffer.delete_forward(),
            NativeKey::Named(NamedKey::Enter) => doc.buffer.insert_newline_with_indent(),
            NativeKey::Named(NamedKey::Tab) => doc.buffer.insert_tab(),
            NativeKey::Named(NamedKey::Space) => doc.buffer.insert_text(" "),
            NativeKey::Character(ch) if !ctrl && !alt => {
                let filtered: String = ch.chars().filter(|c| !c.is_control()).collect();
                if !filtered.is_empty() {
                    doc.buffer.insert_text(&filtered);
                } else {
                    handled = false;
                }
            }
            _ => {
                handled = false;
            }
        }

        if handled {
            let cur = doc.buffer.cursor();
            let total = doc.buffer.line_count();
            doc.viewport.ensure_cursor_visible(cur, total);
            app.refresh_editor(&ui);
            return EventResult::PreventDefault;
        }

        EventResult::Propagate
    });

    #[cfg(debug_assertions)]
    if std::env::args().any(|a| a == "--smoke-test") {
        smoke::run(&ui);
        ui.show()?;
        slint::run_event_loop_until_quit()?;
        return Ok(());
    }

    ui.run()?;
    Ok(())
}
