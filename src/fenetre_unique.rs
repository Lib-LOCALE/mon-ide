//! Une seule fenêtre : si Mon IDE est déjà ouvert, on lui confie le fichier et on s'arrête là.
//! La fenêtre ouverte écoute sur la boucle locale ; un jeton privé écarte les autres programmes.

use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

const REPONSE: &[u8] = b"ok\n";

fn fiche() -> Option<PathBuf> {
    Some(settings::IdeSettings::config_path()?.with_file_name("fenetre.txt"))
}

/// Confie `demande` à la fenêtre déjà ouverte. Vrai si elle l'a prise.
pub fn confier(demande: &str) -> bool {
    fiche().is_some_and(|f| confier_a(&f, demande).is_some())
}

fn confier_a(fiche: &Path, demande: &str) -> Option<()> {
    if demande.contains('\n') {
        return None;
    }
    let texte = std::fs::read_to_string(fiche).ok()?;
    let (port, jeton) = texte.trim().split_once(' ')?;
    let adresse = SocketAddr::from((Ipv4Addr::LOCALHOST, port.parse().ok()?));
    let delai = Duration::from_millis(150);
    let mut flux = TcpStream::connect_timeout(&adresse, delai).ok()?;
    flux.set_read_timeout(Some(delai * 4)).ok()?;
    flux.write_all(format!("{jeton}\n{demande}\n").as_bytes())
        .ok()?;
    let mut recu = [0; REPONSE.len()];
    flux.read_exact(&mut recu).ok()?;
    (recu == REPONSE).then_some(())
}

/// Présence de cette fenêtre ; la fiche s'efface à la fermeture.
pub struct Presence {
    fiche: PathBuf,
    contenu: String,
}

impl Drop for Presence {
    fn drop(&mut self) {
        // Une fenêtre plus récente a pu prendre la place.
        if std::fs::read_to_string(&self.fiche).is_ok_and(|t| t == self.contenu) {
            let _ = std::fs::remove_file(&self.fiche);
        }
    }
}

/// Écoute les demandes des prochains lancements.
pub fn ecouter(recevoir: impl Fn(String) + Send + 'static) -> Option<Presence> {
    ecouter_sur(fiche()?, recevoir)
}

fn ecouter_sur(fiche: PathBuf, recevoir: impl Fn(String) + Send + 'static) -> Option<Presence> {
    let ecoute = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
    let hasard = || std::hash::RandomState::new().build_hasher().finish();
    let jeton = format!("{:016x}{:016x}", hasard(), hasard());
    let contenu = format!("{} {jeton}", ecoute.local_addr().ok()?.port());
    std::fs::create_dir_all(fiche.parent()?).ok()?;
    std::fs::write(&fiche, &contenu).ok()?;
    std::thread::spawn(move || {
        for flux in ecoute.incoming().flatten() {
            if let Some(demande) = lire(flux, &jeton) {
                recevoir(demande);
            }
        }
    });
    Some(Presence { fiche, contenu })
}

fn lire(mut flux: TcpStream, jeton: &str) -> Option<String> {
    flux.set_read_timeout(Some(Duration::from_millis(500)))
        .ok()?;
    let mut lignes = BufReader::new((&flux).take(64 * 1024)).lines();
    if lignes.next()?.ok()? != jeton {
        return None;
    }
    let demande = lignes.next()?.ok()?;
    drop(lignes);
    flux.write_all(REPONSE).ok()?;
    Some(demande)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_fenetre_ouverte_recoit_le_fichier_et_refuse_un_mauvais_jeton() {
        let fiche = std::env::temp_dir().join(format!("mon-ide-{}.txt", std::process::id()));
        let (tx, rx) = std::sync::mpsc::channel();
        let presence = ecouter_sur(fiche.clone(), move |d| tx.send(d).unwrap()).unwrap();
        let demande = r"C:\Mes projets\été.rs:12";
        assert!(confier_a(&fiche, demande).is_some());
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), demande);

        let port = presence.contenu.split_once(' ').unwrap().0.to_string();
        let fausse = fiche.with_extension("faux");
        std::fs::write(&fausse, format!("{port} mauvais")).unwrap();
        assert!(confier_a(&fausse, demande).is_none());
        assert!(rx.try_recv().is_err());
        std::fs::remove_file(fausse).unwrap();

        drop(presence);
        assert!(!fiche.exists());
    }
}
