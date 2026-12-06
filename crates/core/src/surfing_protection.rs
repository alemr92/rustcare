//! Protección de Navegación (Surfing Protection): bloqueo de dominios en hosts y auditoría de extensiones
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

const BLOCK_START: &str = "# >>> RustCare Surfing Protection";
const BLOCK_END: &str = "# <<< RustCare Surfing Protection";

const BLOCKED_DOMAINS: &[&str] = &[
    "adservice.google.com",
    "pagead2.googlesyndication.com",
    "googleads.g.doubleclick.net",
    "telemetry.microsoft.com",
    "vortex.data.microsoft.com",
    "watson.telemetry.microsoft.com",
    "metrics.icloud.com",
    "ads.yahoo.com",
    "analytics.tiktok.com",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserExtensionInfo {
    pub browser: String,
    pub id: String,
    pub name: String,
    pub version: String,
    pub broad_permissions: bool,
}

pub struct SurfingProtectionEngine;

impl SurfingProtectionEngine {
    pub fn hosts_path() -> PathBuf {
        #[cfg(windows)]
        {
            let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
            PathBuf::from(root).join("System32\\drivers\\etc\\hosts")
        }
        #[cfg(not(windows))]
        {
            PathBuf::from("/etc/hosts")
        }
    }

    pub fn is_hosts_protection_enabled() -> bool {
        let Ok(raw) = fs::read_to_string(Self::hosts_path()) else {
            return false;
        };
        raw.contains(BLOCK_START)
    }

    pub fn toggle_hosts_block(existing: &str, enable: bool) -> String {
        let mut cleaned_lines: Vec<&str> = Vec::new();
        let mut in_block = false;
        for line in existing.lines() {
            let trimmed = line.trim();
            if trimmed == BLOCK_START {
                in_block = true;
                continue;
            }
            if trimmed == BLOCK_END {
                in_block = false;
                continue;
            }
            if !in_block {
                cleaned_lines.push(line);
            }
        }
        while cleaned_lines.last().is_some_and(|l| l.trim().is_empty()) {
            cleaned_lines.pop();
        }
        let mut out = cleaned_lines.join("\r\n");
        if enable {
            if !out.is_empty() {
                out.push_str("\r\n\r\n");
            }
            out.push_str(BLOCK_START);
            out.push_str("\r\n");
            for d in BLOCKED_DOMAINS {
                out.push_str(&format!("0.0.0.0 {}\r\n", d));
            }
            out.push_str(BLOCK_END);
            out.push_str("\r\n");
        } else if !out.is_empty() {
            out.push_str("\r\n");
        }
        out
    }

    pub fn set_hosts_protection(enabled: bool) -> anyhow::Result<String> {
        #[cfg(windows)]
        if !crate::security::is_elevated() {
            anyhow::bail!("Modificar el archivo hosts requiere ejecutar RustCare como Administrador.");
        }
        let path = Self::hosts_path();
        let current = fs::read_to_string(&path).unwrap_or_default();
        let backup = path.with_extension("rustcare.bak");
        if !backup.exists() && !current.is_empty() {
            let _ = fs::write(&backup, &current);
        }
        let updated = Self::toggle_hosts_block(&current, enabled);
        fs::write(&path, updated)?;
        Ok(if enabled {
            format!("Protección Surfing activada: {} dominios bloqueados en hosts.", BLOCKED_DOMAINS.len())
        } else {
            "Bloqueo de RustCare eliminado del archivo hosts.".into()
        })
    }

    /// Audita extensiones instaladas en Chrome, Edge y Brave
    pub fn audit_browser_extensions() -> Vec<BrowserExtensionInfo> {
        let mut out = Vec::new();
        let Ok(local) = std::env::var("LOCALAPPDATA") else {
            return out;
        };
        let base = PathBuf::from(local);
        let browsers = [
            ("Google Chrome", base.join(r"Google\Chrome\User Data\Default\Extensions")),
            ("Microsoft Edge", base.join(r"Microsoft\Edge\User Data\Default\Extensions")),
            ("Brave", base.join(r"BraveSoftware\Brave-Browser\User Data\Default\Extensions")),
        ];

        for (browser_name, ext_dir) in browsers {
            let Ok(ids) = fs::read_dir(&ext_dir) else {
                continue;
            };
            for id_entry in ids.flatten() {
                let id_path = id_entry.path();
                if !id_path.is_dir() {
                    continue;
                }
                let ext_id = id_entry.file_name().to_string_lossy().to_string();
                let Ok(vers) = fs::read_dir(&id_path) else {
                    continue;
                };
                if let Some(ver_entry) = vers.flatten().find(|v| v.path().is_dir()) {
                    let manifest_path = ver_entry.path().join("manifest.json");
                    if let Ok(raw) = fs::read_to_string(manifest_path) {
                        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) {
                            let name = json
                                .get("name")
                                .and_then(|v| v.as_str())
                                .unwrap_or(&ext_id)
                                .to_string();
                            let version = json
                                .get("version")
                                .and_then(|v| v.as_str())
                                .unwrap_or("?")
                                .to_string();
                            let perms_str = json.get("permissions").map(|v| v.to_string()).unwrap_or_default();
                            let broad = perms_str.contains("<all_urls>") || perms_str.contains("webRequestBlocking");
                            out.push(BrowserExtensionInfo {
                                browser: browser_name.to_string(),
                                id: ext_id,
                                name: if name.starts_with("__MSG_") { format!("Extensión {}", ver_entry.file_name().to_string_lossy()) } else { name },
                                version,
                                broad_permissions: broad,
                            });
                        }
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_toggle_hosts_block_roundtrip() {
        let base = "127.0.0.1 localhost\r\n";
        let enabled = SurfingProtectionEngine::toggle_hosts_block(base, true);
        assert!(enabled.contains(BLOCK_START));
        assert!(enabled.contains("0.0.0.0 telemetry.microsoft.com"));

        let disabled = SurfingProtectionEngine::toggle_hosts_block(&enabled, false);
        assert!(!disabled.contains(BLOCK_START));
        assert!(disabled.contains("127.0.0.1 localhost"));
    }

    #[test]
    fn test_audit_browser_extensions_runs() {
        let _ = SurfingProtectionEngine::audit_browser_extensions();
    }
}
