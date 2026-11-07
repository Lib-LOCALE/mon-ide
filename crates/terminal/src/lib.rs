use std::path::Path;
use std::process::Command;

/// Panneau de journal / terminal intégré (V1 : exécution de commandes rapides & logs, V2 : PTY complet).
pub struct TerminalSession {
    lines: Vec<String>,
}

impl Default for TerminalSession {
    fn default() -> Self {
        Self::new()
    }
}

impl TerminalSession {
    pub fn new() -> Self {
        Self {
            lines: vec![
                "Bienvenue ! Cliquez sur « Lancer le programme » en haut ou « Vérifier le code » ci-dessus.".into(),
                "Vous pouvez aussi cliquer sur « Guide simple » en haut à droite pour voir les 3 étapes de base.".into(),
            ],
        }
    }

    pub fn clear(&mut self) {
        self.lines.clear();
        self.lines
            .push("Journal effacé. Prêt pour une nouvelle commande.".into());
    }

    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    pub fn push_line(&mut self, line: impl Into<String>) {
        self.lines.push(line.into());
        if self.lines.len() > 200 {
            let drain = self.lines.len() - 200;
            self.lines.drain(0..drain);
        }
    }

    pub fn run_quick_command(&mut self, cmd_line: &str, workdir: &Path, host_mode: bool) {
        let trimmed = cmd_line.trim();
        if trimmed.is_empty() {
            return;
        }
        let prefix = if host_mode { "[Hôte]" } else { "[Local]" };
        self.push_line(format!("{prefix} $ {trimmed}"));

        let output = if host_mode && Path::new("/.flatpak-info").exists() {
            Command::new("flatpak-spawn")
                .arg("--host")
                .arg(format!("--directory={}", workdir.display()))
                .arg("sh")
                .arg("-c")
                .arg(trimmed)
                .output()
        } else {
            Command::new("sh")
                .current_dir(workdir)
                .arg("-c")
                .arg(trimmed)
                .output()
        };

        match output {
            Ok(out) => {
                let stdout = String::from_utf8_lossy(&out.stdout);
                let stderr = String::from_utf8_lossy(&out.stderr);
                for line in stdout.lines().chain(stderr.lines()).take(25) {
                    self.push_line(format!("  {line}"));
                }
                if stdout.trim().is_empty() && stderr.trim().is_empty() {
                    self.push_line(format!("  (Terminé avec le code {})", out.status));
                }
            }
            Err(err) => {
                self.push_line(format!("  Erreur d'exécution : {err}"));
            }
        }
    }
}
