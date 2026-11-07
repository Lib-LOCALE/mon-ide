use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticItem {
    pub severity: String,
    pub message: String,
    pub line: usize,
}

/// État du client LSP (Fondation V2 pour `rust-analyzer`).
#[derive(Debug, Clone)]
pub struct LspStatus {
    pub server_name: String,
    pub available: bool,
}

impl Default for LspStatus {
    fn default() -> Self {
        Self::detect()
    }
}

impl LspStatus {
    pub fn detect() -> Self {
        let available = std::process::Command::new("rust-analyzer")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        Self {
            server_name: "rust-analyzer".into(),
            available,
        }
    }

    pub fn status_label_fr(&self) -> String {
        if self.available {
            format!("{} (prêt)", self.server_name)
        } else {
            format!("{} (V2)", self.server_name)
        }
    }
}
