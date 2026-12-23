#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod clavier;
mod fenetre_unique;
mod mesure;
mod rendu;
#[cfg(debug_assertions)]
mod smoke;

use app::IdeApp;
use editor_core::Position;
use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent};
use slint::{CloseRequestResponse, ComponentHandle, Timer, TimerMode};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use syntax::{CatppuccinFlavor, SyntaxEngine};
use workspace::{Cible, ProjectWorkspace};

slint::include_modules!();

/// Branche un signal de l'écran sur l'état de l'application.
macro_rules! sur {
    ($ui:ident, $app:ident, $signal:ident, |$etat:ident, $fenetre:ident $(, $arg:ident)*| $corps:block) => {{
        let app = $app.clone();
        let weak = $ui.as_weak();
        $ui.$signal(move |$($arg),*| {
            let Some($fenetre) = weak.upgrade() else { return };
            #[allow(unused_mut)]
            let mut $etat = app.borrow_mut();
            $corps
        });
    }};
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let debut = Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let option = |nom: &str| args.iter().any(|a| a == nom);
    let mesure = Rc::new(mesure::Mesure::new(debut, option("--mesure")));
    let position = args.iter().position(|a| a == "--position").and_then(|i| {
        let (x, y) = args.get(i + 1)?.split_once(',')?;
        Some((x.parse::<i32>().ok()?, y.parse::<i32>().ok()?))
    });
    let demande = args
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || args[i - 1] != "--position"))
        .map_or(".", |(_, a)| a.as_str());

    // Les essais gardent leur propre fenêtre.
    let partagee = option("--partager")
        || (position.is_none() && !option("--mesure") && !option("--smoke-test"));
    if partagee {
        let absolue = std::path::absolute(demande).unwrap_or_else(|_| PathBuf::from(demande));
        if fenetre_unique::confier(&absolue.to_string_lossy()) {
            return Ok(());
        }
    }

    let cible = Cible::lire(demande);
    let selector = slint::BackendSelector::new()
        .backend_name("winit".into())
        .with_winit_window_attributes_hook(move |a| match position {
            // Fenêtre placée par un outil : jamais au premier plan.
            Some((x, y)) => a
                .with_position(slint::winit_030::winit::dpi::PhysicalPosition::new(x, y))
                .with_active(false),
            None => a,
        });
    // Sous Windows, le rendu logiciel s'affiche bien plus vite qu'OpenGL au démarrage.
    #[cfg(windows)]
    let selector = if std::env::var_os("SLINT_BACKEND").is_none() {
        selector.renderer_name("software".into())
    } else {
        selector
    };
    selector.select()?;
    let _ = slint::set_xdg_app_id("io.github.lib_locale.mon_ide");

    let ui = MainWindow::new()?;
    mesure.etape("fenetre");
    let app = Rc::new(RefCell::new(IdeApp::new(&cible, debut)));
    app.borrow().refresh_ui(&ui);
    mesure.etape("ecran rempli");

    // Coloration préparée hors du fil d'affichage
    let (envoi, reception) = std::sync::mpsc::channel();
    sur!(ui, app, on_syntax_ready, |etat, ui| {
        if let Ok(moteur) = reception.try_recv() {
            etat.recevoir_coloration(moteur);
            etat.refresh_ui(&ui);
        }
    });
    {
        let weak = ui.as_weak();
        let fichier = cible.fichier_a_montrer();
        std::thread::spawn(move || {
            if envoi
                .send(SyntaxEngine::prepare(fichier.as_deref()))
                .is_ok()
            {
                let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_syntax_ready());
            }
        });
    }

    // Fichiers du projet, lus eux aussi à part
    let (envoi, reception) = std::sync::mpsc::channel::<ProjectWorkspace>();
    let lire_projet = {
        let weak = ui.as_weak();
        move |racine: PathBuf| {
            let (envoi, weak) = (envoi.clone(), weak.clone());
            std::thread::spawn(move || {
                if envoi.send(ProjectWorkspace::open(racine)).is_ok() {
                    let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_project_loaded());
                }
            });
        }
    };
    sur!(ui, app, on_project_loaded, |etat, ui| {
        if let Ok(projet) = reception.try_recv()
            && projet.root() == etat.workspace.root()
        {
            etat.workspace = projet;
            etat.refresh_sidebar(&ui);
        }
    });
    lire_projet(app.borrow().workspace.root().to_path_buf());

    // Un autre lancement de Mon IDE confie son fichier à cette fenêtre
    sur!(ui, app, on_ouvrir_demande, |etat, ui, demande| {
        let cible = Cible::lire(&demande);
        let nouveau = etat.changer_projet(&cible.racine);
        let fichier = match nouveau {
            true => cible.fichier_a_montrer(),
            false => cible.fichier.clone(),
        };
        if fichier.is_some_and(|f| etat.ouvrir(&f, &ui))
            && let Some(ligne) = cible.ligne
        {
            etat.aller_a_la_ligne(ligne);
        }
        if nouveau {
            lire_projet(etat.workspace.root().to_path_buf());
        }
        etat.refresh_ui(&ui);
        if position.is_some() {
            return;
        }
        ui.window().with_winit_window(|f| {
            f.set_minimized(false);
            f.focus_window();
        });
    });
    let _presence = partagee
        .then(|| {
            let weak = ui.as_weak();
            fenetre_unique::ecouter(move |demande| {
                let _ =
                    weak.upgrade_in_event_loop(move |ui| ui.invoke_ouvrir_demande(demande.into()));
            })
        })
        .flatten();

    // Fin de coloration d'un gros fichier, image par image
    {
        let etat = Rc::downgrade(&app);
        let weak = ui.as_weak();
        let relance = app.borrow().relance.clone();
        relance.start(TimerMode::SingleShot, Duration::from_millis(1), move || {
            if let (Some(app), Some(ui)) = (etat.upgrade(), weak.upgrade()) {
                app.borrow().refresh_editor(&ui);
            }
        });
    }

    // Un agent modifie le fichier affiché : on suit
    let veille = Timer::default();
    {
        let app = app.clone();
        let weak = ui.as_weak();
        veille.start(TimerMode::Repeated, Duration::from_secs(1), move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut etat = app.borrow_mut();
            if etat.relire_si_change() {
                ui.set_status_message("Fichier mis à jour".into());
                etat.refresh_ui(&ui);
            }
        });
    }

    sur!(ui, app, on_editor_resized, |etat, ui, lignes, colonnes| {
        etat.colonnes_visibles = colonnes.max(1) as usize;
        let lignes = lignes.max(1) as usize;
        if etat.lignes_visibles != lignes {
            etat.lignes_visibles = lignes;
            for doc in &mut etat.documents {
                doc.viewport.visible_line_count = lignes;
            }
            etat.refresh_editor(&ui);
        }
    });
    sur!(ui, app, on_basculer_edition, |etat, ui| {
        ui.set_en_edition(!ui.get_en_edition());
        etat.refresh_editor(&ui);
    });
    sur!(ui, app, on_save_active_file, |etat, ui| {
        etat.enregistrer(&ui);
        etat.refresh_ui(&ui);
    });
    sur!(ui, app, on_adjust_font_size, |etat, ui, delta| {
        etat.zoomer(delta);
        etat.refresh_ui(&ui);
    });
    sur!(ui, app, on_open_file_entry, |etat, ui, i| {
        if let Some(entree) = etat.workspace.entries().get(i as usize).cloned() {
            if entree.is_dir {
                etat.basculer_dossier(&entree.rel_path);
                etat.refresh_sidebar(&ui);
            } else if etat.ouvrir(&entree.path, &ui) {
                etat.refresh_ui(&ui);
            }
        }
    });
    sur!(ui, app, on_ouvrir_miette, |etat, ui, dossier| {
        etat.deplier(&dossier);
        ui.set_show_sidebar(true);
        etat.refresh_sidebar(&ui);
    });

    sur!(
        ui,
        app,
        on_editor_line_clicked,
        |etat, ui, ligne, colonne, etendre| {
            let buffer = &mut etat.doc_mut().buffer;
            let avant = (buffer.selection(), buffer.cursor());
            let line = ligne.max(0) as usize;
            if colonne < 0 {
                // Dans la marge : la ligne entière
                buffer.select_line(line, etendre);
            } else {
                let column = buffer.colonne_depuis_affichage(line, colonne as usize);
                buffer.set_cursor(Position { line, column }, etendre);
            }
            if (buffer.selection(), buffer.cursor()) != avant {
                etat.refresh_editor(&ui);
            }
        }
    );
    sur!(ui, app, on_editor_scroll, |etat, ui, delta| {
        let doc = etat.doc_mut();
        let avant = doc.viewport.first_visible_line;
        let total = doc.buffer.line_count();
        doc.viewport.scroll_by(delta as isize, total);
        if doc.viewport.first_visible_line != avant {
            etat.refresh_editor(&ui);
        }
    });
    sur!(ui, app, on_editor_scroll_cols, |etat, ui, delta| {
        let doc = etat.doc_mut();
        let debut = doc.viewport.first_visible_line;
        let fin = (debut + doc.viewport.visible_line_count).min(doc.buffer.line_count());
        let plus_longue = (debut..fin)
            .map(|l| doc.buffer.colonne_affichee(l, doc.buffer.line_len_chars(l)))
            .max()
            .unwrap_or(0);
        let voulue = doc.premiere_colonne.saturating_add_signed(delta as isize);
        doc.premiere_colonne = voulue.min(plus_longue.saturating_sub(10));
        ui.set_first_col(doc.premiere_colonne as i32);
    });
    sur!(ui, app, on_editor_scroll_to_line, |etat, ui, ligne| {
        let doc = etat.doc_mut();
        let total = doc.buffer.line_count();
        doc.viewport.scroll_to(ligne.max(0) as usize, total);
        etat.refresh_editor(&ui);
    });

    sur!(ui, app, on_set_theme_flavor, |etat, ui, i| {
        etat.set_flavor(CatppuccinFlavor::all()[i.clamp(0, 3) as usize]);
        etat.refresh_ui(&ui);
    });
    sur!(ui, app, on_open_command_palette, |etat, ui, fichiers| {
        etat.ouvrir_palette(fichiers, &ui);
    });
    sur!(ui, app, on_update_palette_query, |etat, ui, mot| {
        etat.filtrer_palette(&mot, &ui);
    });
    sur!(ui, app, on_execute_palette_item, |etat, ui, i| {
        etat.choisir_dans_palette(i.max(0) as usize, &ui);
    });

    sur!(ui, app, on_chercher, |etat, ui, _mot| {
        etat.chercher(&ui, true);
    });
    sur!(ui, app, on_find_next, |etat, ui| {
        etat.chercher(&ui, false);
    });
    sur!(ui, app, on_replace_next, |etat, ui| {
        let (mot, neuf) = (ui.get_find_query(), ui.get_replace_query());
        etat.doc_mut().buffer.replace_next(&mot, &neuf, false);
        etat.chercher(&ui, false);
    });
    sur!(ui, app, on_replace_all, |etat, ui| {
        let (mot, neuf) = (ui.get_find_query(), ui.get_replace_query());
        let n = etat.doc_mut().buffer.replace_all(&mot, &neuf, false);
        ui.set_status_message(format!("{n} remplacements").into());
        etat.chercher(&ui, true);
    });

    let (envoi, reception) = std::sync::mpsc::channel::<Vec<String>>();
    sur!(ui, app, on_console_repond, |etat, ui| {
        for ligne in reception.try_iter().flatten() {
            etat.terminal.push_line(ligne);
        }
        etat.refresh_console(&ui);
    });
    sur!(
        ui,
        app,
        on_execute_terminal_command,
        |etat, ui, commande| {
            let dossier = etat.workspace.root().to_path_buf();
            let (envoi, weak) = (envoi.clone(), ui.as_weak());
            etat.terminal.lancer(&commande, dossier, move |lignes| {
                if envoi.send(lignes).is_ok() {
                    let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_console_repond());
                }
            });
            etat.refresh_console(&ui);
        }
    );

    // Fermer ne perd jamais une modification sans le demander
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.window().on_close_requested(move || {
            let etat = app.borrow();
            let restants = etat.a_enregistrer();
            let (false, Some(ui)) = (restants.is_empty(), weak.upgrade()) else {
                return CloseRequestResponse::HideWindow;
            };
            let noms: Vec<String> = restants
                .iter()
                .map(|i| etat.documents[*i].buffer.title())
                .collect();
            ui.set_a_enregistrer(noms.join(", ").into());
            ui.set_show_quitter(true);
            CloseRequestResponse::KeepWindowShown
        });
    }
    sur!(ui, app, on_quitter_en_enregistrant, |etat, ui| {
        for i in etat.a_enregistrer() {
            etat.actif = i;
            if !etat.enregistrer(&ui) {
                ui.set_show_quitter(false);
                etat.refresh_ui(&ui);
                return;
            }
        }
        let _ = slint::quit_event_loop();
    });
    ui.on_quitter_sans_enregistrer(|| {
        let _ = slint::quit_event_loop();
    });

    let presse_papiers = Rc::new(RefCell::new(arboard::Clipboard::new().ok()));
    {
        let presse_papiers = presse_papiers.clone();
        sur!(ui, app, on_copy_selection, |etat, ui| {
            clavier::copier(&etat, &presse_papiers);
            ui.set_status_message("Copié".into());
        });
    }

    let mut clavier = clavier::Clavier::new(app.clone(), presse_papiers);
    let weak = ui.as_weak();
    ui.window().on_winit_window_event(move |_, event| {
        let Some(ui) = weak.upgrade() else {
            return EventResult::Propagate;
        };
        match event {
            WindowEvent::RedrawRequested => {
                mesure.image_demandee(&ui);
                if let Ok(mut etat) = app.try_borrow_mut()
                    && let Some(debut) = etat.ouverture.take()
                {
                    let weak = ui.as_weak();
                    // S'exécute juste après le dessin de cette image.
                    Timer::single_shot(Duration::ZERO, move || {
                        if let Some(ui) = weak.upgrade() {
                            let ms = debut.elapsed().as_millis();
                            ui.set_status_message(format!("Ouvert en {ms} ms").into());
                        }
                    });
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                if let Ok(etat) = app.try_borrow() {
                    etat.relance.restart();
                }
            }
            _ => return clavier.evenement(&ui, event),
        }
        EventResult::Propagate
    });

    #[cfg(debug_assertions)]
    if option("--smoke-test") {
        smoke::run(&ui);
    }

    ui.run()?;
    Ok(())
}
