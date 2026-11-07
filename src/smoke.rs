use crate::MainWindow;
use slint::{ComponentHandle, Model};

pub fn run(ui: &MainWindow) {
    let weak = ui.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(600), move || {
        let ui = weak.unwrap();
        assert!(ui.get_visible_lines().row_count() > 0);
        // Simuler une sélection multi-lignes à la souris (glisser de la ligne 3 à la ligne 7)
        ui.invoke_editor_line_clicked(3, 4, false);
        ui.invoke_editor_line_clicked(7, 24, true);
        assert!(ui.get_has_active_selection());
        step(ui.as_weak(), 0);
    });
}

fn step(weak: slint::Weak<MainWindow>, index: usize) {
    slint::Timer::single_shot(std::time::Duration::from_millis(400), move || {
        let ui = weak.unwrap();
        let names = [
            "mocha-main",
            "latte-theme",
            "frappe-palette",
            "macchiato-bench-1mb",
        ];
        let buffer = ui
            .window()
            .take_snapshot()
            .expect("Capture du rendu natif Wayland");
        let prefix = std::env::var("MON_IDE_SCREENSHOT").unwrap_or_else(|_| "/tmp/mon-ide".into());
        let path = format!("{prefix}-{}.ppm", names[index]);
        let mut bytes = format!("P6\n{} {}\n255\n", buffer.width(), buffer.height()).into_bytes();
        for pixel in buffer.as_slice() {
            bytes.extend_from_slice(&[pixel.r, pixel.g, pixel.b]);
        }
        std::fs::write(&path, bytes).unwrap();

        match index {
            0 => {
                // Basculer sur Catppuccin Latte (clair) + afficher le bandeau Guide simple + grossir le texte (A+)
                ui.invoke_set_theme_flavor(1);
                ui.set_show_help_banner(true);
                ui.invoke_adjust_font_size(2);
                assert_eq!(ui.get_theme_name().as_str(), "Catppuccin Latte");
            }
            1 => {
                // Basculer sur Catppuccin Frappé + ouvrir la palette d'actions claires
                ui.set_show_help_banner(false);
                ui.invoke_adjust_font_size(-2);
                ui.invoke_set_theme_flavor(2);
                assert_eq!(ui.get_theme_name().as_str(), "Catppuccin Frappé");
                ui.invoke_open_command_palette(false);
                assert!(ui.get_show_palette());
            }
            2 => {
                // Fermer la palette, basculer sur Macchiato + lancer le benchmark 1 Mo
                ui.set_show_palette(false);
                ui.invoke_set_theme_flavor(3);
                assert_eq!(ui.get_theme_name().as_str(), "Catppuccin Macchiato");
                ui.invoke_run_1mb_benchmark();
                assert!(ui.get_total_lines() > 30_000);
            }
            _ => {
                // Revenir sur Mocha et terminer
                ui.invoke_set_theme_flavor(0);
                println!(
                    "Smoke test Wayland OK : 4 thèmes Catppuccin, barre d'actions, zoom A+/A-, guide simple, palette Nucleo, rendu virtualisé 1 Mo ; captures {prefix}-*.ppm"
                );
                slint::quit_event_loop().unwrap();
                return;
            }
        }
        step(ui.as_weak(), index + 1);
    });
}
