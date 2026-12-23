//! Chronomètre : `mon-ide --mesure [--position x,y] CHEMIN` affiche le temps jusqu'à la première
//! image, fait défiler le fichier, puis quitte. Sert à vérifier la vitesse, pas à l'utilisateur.

use crate::MainWindow;
use slint::{ComponentHandle, Timer};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

const IMAGES: usize = 120;

pub struct Mesure {
    debut: Instant,
    active: bool,
    vue: Cell<bool>,
}

impl Mesure {
    pub fn new(debut: Instant, active: bool) -> Self {
        Self {
            debut,
            active,
            vue: Cell::new(false),
        }
    }

    pub fn etape(&self, nom: &str) {
        if self.active {
            println!(
                "{nom:<16}{:>8.1} ms",
                self.debut.elapsed().as_secs_f64() * 1e3
            );
        }
    }

    /// Appelée à chaque demande de dessin ; la suite s'exécute une fois l'image dessinée.
    pub fn image_demandee(self: &Rc<Self>, ui: &MainWindow) {
        if !self.active || self.vue.replace(true) {
            return;
        }
        let mesure = self.clone();
        let weak = ui.as_weak();
        Timer::single_shot(Duration::ZERO, move || {
            mesure.etape("premiere image");
            // Laisse finir la lecture du projet avant de mesurer le défilement.
            Timer::single_shot(Duration::from_millis(1500), move || {
                if let Some(ui) = weak.upgrade() {
                    defiler(&ui);
                }
                let _ = slint::quit_event_loop();
            });
        });
    }
}

/// Défile de 3 lignes et dessine aussitôt, sans attendre l'écran.
fn defiler(ui: &MainWindow) {
    let mut temps: Vec<f64> = (0..IMAGES)
        .map(|_| {
            let t = Instant::now();
            ui.invoke_editor_scroll(3);
            let _ = ui.window().take_snapshot();
            t.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    temps.sort_by(f64::total_cmp);
    println!(
        "defilement      mediane {:.1} ms, pire {:.1} ms",
        temps[IMAGES / 2],
        temps[IMAGES - 1]
    );
}
