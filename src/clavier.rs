//! Clavier : raccourcis, déplacement et frappe dans le code.

use crate::MainWindow;
use crate::app::IdeApp;
use arboard::Clipboard;
use slint::Model;
use slint::winit_030::{
    EventResult,
    winit::{
        event::{ElementState, KeyEvent, WindowEvent},
        keyboard::{Key, ModifiersState, NamedKey},
    },
};
use std::cell::RefCell;
use std::rc::Rc;

type PressePapiers = Rc<RefCell<Option<Clipboard>>>;

pub fn copier(etat: &IdeApp, presse_papiers: &PressePapiers) {
    let texte = etat.doc().buffer.selected_text();
    if !texte.is_empty()
        && let Some(p) = presse_papiers.borrow_mut().as_mut()
    {
        let _ = p.set_text(texte);
    }
}

pub struct Clavier {
    app: Rc<RefCell<IdeApp>>,
    presse_papiers: PressePapiers,
    touches: ModifiersState,
}

impl Clavier {
    pub fn new(app: Rc<RefCell<IdeApp>>, presse_papiers: PressePapiers) -> Self {
        Self {
            app,
            presse_papiers,
            touches: ModifiersState::empty(),
        }
    }

    pub fn evenement(&mut self, ui: &MainWindow, event: &WindowEvent) -> EventResult {
        match event {
            WindowEvent::ModifiersChanged(m) => self.touches = m.state(),
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && self.touche(ui, event) =>
            {
                return EventResult::PreventDefault;
            }
            _ => {}
        }
        EventResult::Propagate
    }

    /// Vrai si la touche a servi ici.
    fn touche(&self, ui: &MainWindow, event: &KeyEvent) -> bool {
        let ctrl = self.touches.control_key() || self.touches.super_key();
        let alt = self.touches.alt_key();
        if event.logical_key == Key::Named(NamedKey::Escape) {
            return fermer_un_panneau(ui);
        }
        if ctrl
            && !alt
            && let Key::Character(c) = &event.logical_key
        {
            return self.raccourci(ui, &c.to_lowercase());
        }
        if ui.get_show_palette() {
            return choisir_au_clavier(ui, &event.logical_key);
        }
        // AltGr arrive comme Ctrl+Alt : « { » ou « @ » restent du texte.
        !ui.get_saisie_active() && self.dans_le_code(ui, event, ctrl && !alt)
    }

    fn raccourci(&self, ui: &MainWindow, touche: &str) -> bool {
        let maj = self.touches.shift_key();
        let mut etat = self.app.borrow_mut();
        match touche {
            "p" => {
                etat.ouvrir_palette(!maj, ui);
                return true;
            }
            "f" => {
                ui.set_show_palette(false);
                ui.invoke_ouvrir_recherche();
                return true;
            }
            "b" => {
                ui.set_show_sidebar(!ui.get_show_sidebar());
                return true;
            }
            "s" => {
                etat.enregistrer(ui);
            }
            "n" => etat.nouveau(ui),
            "e" => ui.set_en_edition(!ui.get_en_edition()),
            "+" | "=" => etat.zoomer(1),
            "-" => etat.zoomer(-1),
            // Le reste appartient au champ en cours de saisie, s'il y en a un.
            _ if ui.get_saisie_active() => return false,
            "a" => etat.doc_mut().buffer.select_all(),
            "c" => {
                copier(&etat, &self.presse_papiers);
                return true;
            }
            "x" | "v" | "z" | "y" if !ui.get_en_edition() => {
                rappeler_lecture_seule(ui);
                return true;
            }
            "x" => {
                copier(&etat, &self.presse_papiers);
                let buffer = &mut etat.doc_mut().buffer;
                if !buffer.selection().is_empty() {
                    buffer.insert_text("");
                }
            }
            "v" => {
                let texte = self
                    .presse_papiers
                    .borrow_mut()
                    .as_mut()
                    .and_then(|p| p.get_text().ok());
                if let Some(texte) = texte {
                    etat.doc_mut().buffer.insert_text(&texte);
                }
            }
            "z" if !maj => {
                etat.doc_mut().buffer.undo();
            }
            "z" | "y" => {
                etat.doc_mut().buffer.redo();
            }
            _ => return false,
        }
        if matches!(touche, "x" | "v" | "z" | "y") {
            etat.suivre_curseur();
            etat.refresh_editor(ui);
        } else {
            etat.refresh_ui(ui);
        }
        true
    }

    fn dans_le_code(&self, ui: &MainWindow, event: &KeyEvent, ctrl: bool) -> bool {
        let maj = self.touches.shift_key();
        let mut etat = self.app.borrow_mut();
        let doc = etat.doc_mut();
        let page = doc.viewport.visible_line_count;
        let buffer = &mut doc.buffer;
        let deplace = match &event.logical_key {
            Key::Named(n) => match n {
                NamedKey::ArrowLeft => {
                    buffer.move_left(maj);
                    true
                }
                NamedKey::ArrowRight => {
                    buffer.move_right(maj);
                    true
                }
                NamedKey::ArrowUp => {
                    buffer.move_up(maj);
                    true
                }
                NamedKey::ArrowDown => {
                    buffer.move_down(maj);
                    true
                }
                NamedKey::Home if ctrl => {
                    buffer.set_cursor(Default::default(), maj);
                    true
                }
                NamedKey::End if ctrl => {
                    let fin = buffer.char_idx_to_position(buffer.len_chars());
                    buffer.set_cursor(fin, maj);
                    true
                }
                NamedKey::Home => {
                    buffer.move_home(maj);
                    true
                }
                NamedKey::End => {
                    buffer.move_end(maj);
                    true
                }
                NamedKey::PageUp => {
                    buffer.move_page_up(page, maj);
                    true
                }
                NamedKey::PageDown => {
                    buffer.move_page_down(page, maj);
                    true
                }
                _ => false,
            },
            _ => false,
        };
        if !deplace {
            let texte = match &event.logical_key {
                Key::Character(c) if !ctrl => c.chars().filter(|c| !c.is_control()).collect(),
                Key::Named(NamedKey::Space) => " ".to_string(),
                _ => String::new(),
            };
            let edite = !texte.is_empty()
                || matches!(
                    event.logical_key,
                    Key::Named(
                        NamedKey::Backspace | NamedKey::Delete | NamedKey::Enter | NamedKey::Tab
                    )
                );
            if !edite {
                return false;
            }
            if !ui.get_en_edition() {
                rappeler_lecture_seule(ui);
                return true;
            }
            match event.logical_key {
                Key::Named(NamedKey::Backspace) => buffer.delete_backward(),
                Key::Named(NamedKey::Delete) => buffer.delete_forward(),
                Key::Named(NamedKey::Enter) => buffer.insert_newline_with_indent(),
                Key::Named(NamedKey::Tab) => buffer.insert_tab(),
                _ => buffer.insert_text(&texte),
            }
        }
        etat.suivre_curseur();
        etat.refresh_editor(ui);
        true
    }
}

fn rappeler_lecture_seule(ui: &MainWindow) {
    ui.set_status_message("Lecture seule : cliquer sur Modifier pour écrire".into());
}

fn fermer_un_panneau(ui: &MainWindow) -> bool {
    if ui.get_show_quitter() {
        ui.set_show_quitter(false);
    } else if ui.get_show_palette() {
        ui.set_show_palette(false);
    } else if ui.get_show_about() {
        ui.set_show_about(false);
    } else if ui.get_saisie_active() {
        ui.invoke_quitter_champs();
    } else {
        return false;
    }
    true
}

fn choisir_au_clavier(ui: &MainWindow, touche: &Key) -> bool {
    let pas = match touche {
        Key::Named(NamedKey::ArrowDown) => 1,
        Key::Named(NamedKey::ArrowUp) => -1,
        _ => return false,
    };
    let dernier = ui.get_palette_items().row_count() as i32 - 1;
    ui.set_palette_selected((ui.get_palette_selected() + pas).clamp(0, dernier.max(0)));
    true
}
