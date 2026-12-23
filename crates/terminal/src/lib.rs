use std::path::PathBuf;
use std::process::Command;

const LIGNES_MAX: usize = 500;

/// Journal de la console : les commandes et ce qu'elles ont répondu.
#[derive(Default)]
pub struct TerminalSession {
    lines: Vec<String>,
}

impl TerminalSession {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.lines.clear();
    }

    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    pub fn push_line(&mut self, line: impl Into<String>) {
        self.lines.push(line.into());
        let trop = self.lines.len().saturating_sub(LIGNES_MAX);
        self.lines.drain(..trop);
    }

    /// Lance la commande hors du fil d'affichage ; `fini` reçoit toutes les lignes affichées.
    pub fn lancer(
        &mut self,
        commande: &str,
        dossier: PathBuf,
        fini: impl FnOnce(Vec<String>) + Send + 'static,
    ) {
        let commande = commande.trim().to_string();
        if commande.is_empty() {
            return;
        }
        self.push_line(format!("> {commande}"));
        std::thread::spawn(move || fini(executer(&commande, dossier)));
    }
}

fn executer(commande: &str, dossier: PathBuf) -> Vec<String> {
    #[cfg(windows)]
    let mut processus = {
        use std::os::windows::process::CommandExt;
        const SANS_FENETRE: u32 = 0x0800_0000;
        let mut p = Command::new("cmd");
        p.raw_arg(format!("/C {commande}"))
            .creation_flags(SANS_FENETRE);
        p
    };
    #[cfg(not(windows))]
    let mut processus = {
        let mut p = Command::new("sh");
        p.args(["-c", commande]);
        p
    };
    match processus
        .current_dir(dossier)
        .stdin(std::process::Stdio::null())
        .output()
    {
        Ok(sortie) => {
            let mut lignes: Vec<String> = [&sortie.stdout, &sortie.stderr]
                .iter()
                .flat_map(|flux| {
                    String::from_utf8_lossy(flux)
                        .lines()
                        .map(String::from)
                        .collect::<Vec<_>>()
                })
                .collect();
            lignes.push(if sortie.status.success() {
                "Terminé".into()
            } else {
                format!("Échec ({})", sortie.status)
            });
            lignes
        }
        Err(erreur) => vec![format!("Impossible de lancer la commande : {erreur}")],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_commande_repond_sans_bloquer() {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut console = TerminalSession::new();
        console.lancer("echo bonjour", std::env::temp_dir(), move |l| {
            tx.send(l).unwrap();
        });
        assert_eq!(console.lines(), ["> echo bonjour"]);
        let lignes = rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        assert_eq!(lignes[0].trim(), "bonjour");
        assert_eq!(lignes.last().unwrap(), "Terminé");
    }
}
