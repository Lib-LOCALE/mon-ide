use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;

/// Mode d'exécution des outils externes (cargo, rustc, rust-analyzer, git).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExecutionMode {
    /// Exécution isolée dans le conteneur ou environnement courant.
    Sandbox,
    /// Exécution explicite sur l'hôte Pop!_OS via `flatpak-spawn --host` si en Flatpak.
    HostSystem,
}

impl ExecutionMode {
    pub fn label_fr(&self) -> &'static str {
        match self {
            Self::Sandbox => "Sandbox Flatpak",
            Self::HostSystem => "Système Hôte (Pop!_OS)",
        }
    }
}

/// Détecte si l'application tourne à l'intérieur d'un sandbox Flatpak.
pub fn is_running_in_flatpak() -> bool {
    Path::new("/.flatpak-info").exists() || std::env::var_os("FLATPAK_ID").is_some()
}

/// Détecte si la session graphique est Wayland et/ou COSMIC.
pub fn detect_wayland_environment() -> String {
    let wayland = std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".into());
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "COSMIC".into());
    format!("Wayland ({wayland}) · {desktop}")
}

/// Construit une commande adaptée au mode Sandbox ou Hôte (`flatpak-spawn --host`).
pub fn build_tool_command(
    program: &str,
    args: &[&str],
    workdir: &Path,
    mode: ExecutionMode,
) -> Command {
    if mode == ExecutionMode::HostSystem && is_running_in_flatpak() {
        let mut cmd = Command::new("flatpak-spawn");
        cmd.arg("--host")
            .arg(format!("--directory={}", workdir.display()))
            .arg(program)
            .args(args);
        cmd
    } else {
        let mut cmd = Command::new(program);
        cmd.current_dir(workdir).args(args);
        cmd
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_command_and_detects_environment() {
        let env_desc = detect_wayland_environment();
        assert!(env_desc.contains("Wayland"));
        let cmd = build_tool_command(
            "cargo",
            &["--version"],
            Path::new("."),
            ExecutionMode::Sandbox,
        );
        assert_eq!(cmd.get_program(), "cargo");
    }
}
