//! Essai de bout en bout : `cargo run -- --smoke-test [--position x,y] FICHIER` parcourt les
//! écrans et enregistre une capture de chacun (préfixe dans `MON_IDE_SCREENSHOT`).

use crate::MainWindow;
use slint::{ComponentHandle, Model, Timer};
use std::time::Duration;

type Etape = (&'static str, fn(&MainWindow));

const ETAPES: [Etape; 6] = [
    ("lecture", |ui| {
        assert!(!ui.get_en_edition());
        assert!(ui.get_visible_lines().row_count() > 0);
        assert!(ui.get_file_entries().row_count() > 0);
    }),
    ("selection", |ui| {
        let ligne = ui.get_first_visible_line() + 3;
        ui.invoke_editor_line_clicked(ligne, 4, false);
        ui.invoke_editor_line_clicked(ligne + 4, 24, true);
        assert!(ui.get_has_active_selection());
    }),
    ("modification", |ui| {
        ui.invoke_basculer_edition();
        ui.set_find_query("fn".into());
        ui.invoke_chercher("fn".into());
        assert!(ui.get_en_edition() && !ui.get_active_file_dirty());
    }),
    ("palette", |ui| {
        ui.set_find_query("".into());
        ui.invoke_basculer_edition();
        ui.invoke_open_command_palette(true);
        assert!(ui.get_palette_items().row_count() > 0);
    }),
    ("console", |ui| {
        ui.set_show_palette(false);
        ui.set_show_terminal(true);
        ui.invoke_execute_terminal_command("echo bonjour".into());
    }),
    ("clair", |ui| {
        assert!(ui.get_terminal_lines().row_count() >= 3);
        ui.set_show_terminal(false);
        ui.invoke_set_theme_flavor(1);
    }),
];

pub fn run(ui: &MainWindow) {
    etape(ui.as_weak(), 0);
}

fn etape(weak: slint::Weak<MainWindow>, i: usize) {
    Timer::single_shot(Duration::from_millis(900), move || {
        let ui = weak.unwrap();
        let Some((nom, action)) = ETAPES.get(i) else {
            ui.invoke_set_theme_flavor(2);
            println!("Essai réussi");
            slint::quit_event_loop().unwrap();
            return;
        };
        action(&ui);
        let nom = nom.to_string();
        Timer::single_shot(Duration::from_millis(500), move || {
            let ui = weak.unwrap();
            capturer(&ui, &nom);
            etape(ui.as_weak(), i + 1);
        });
    });
}

fn capturer(ui: &MainWindow, nom: &str) {
    let image = ui.window().take_snapshot().expect("capture");
    let prefixe = std::env::var("MON_IDE_SCREENSHOT").unwrap_or_else(|_| {
        let dossier = std::env::temp_dir().join("mon-ide");
        dossier.to_string_lossy().into_owned()
    });
    let mut octets = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
    for p in image.as_slice() {
        octets.extend_from_slice(&[p.r, p.g, p.b]);
    }
    std::fs::write(format!("{prefixe}-{nom}.ppm"), octets).unwrap();
}
