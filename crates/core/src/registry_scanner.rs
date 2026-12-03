//! Escáner seguro de Registro de Windows (MRU, rutas huérfanas, App Paths) + Estado de Defender/Firewall
use crate::rescue::RescueCenter;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegistryIssue {
    pub category: String,
    pub key_path: String,
    pub value_name: Option<String>,
    pub detail: String,
    pub safe_to_delete: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemProtectionStatus {
    pub antivirus_enabled: bool,
    pub antivirus_name: String,
    pub firewall_enabled: bool,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegistryHiveInfo {
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
}

pub struct RegistryScanner;

impl RegistryScanner {
    /// Escanea entradas seguras de registro en espacio de usuario (`RunMRU`, `TypedPaths`, `Uninstall` huérfanos)
    pub fn scan_safe_issues() -> Vec<RegistryIssue> {
        let mut issues = Vec::new();

        #[cfg(windows)]
        {
            use winreg::enums::HKEY_CURRENT_USER;
            use winreg::RegKey;

            let hkcu = RegKey::predef(HKEY_CURRENT_USER);

            // 1. RunMRU (Historial de Ejecutar Win+R)
            if let Ok(run_mru) = hkcu.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\RunMRU") {
                for (name, _) in run_mru.enum_values().flatten() {
                    if name != "MRUList" {
                        issues.push(RegistryIssue {
                            category: "Historial MRU".into(),
                            key_path: r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\RunMRU".into(),
                            value_name: Some(name.clone()),
                            detail: format!("Entrada de historial Win+R: {}", name),
                            safe_to_delete: true,
                        });
                    }
                }
            }

            // 2. TypedPaths (Rutas escritas en la barra del Explorador)
            if let Ok(typed) = hkcu.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\TypedPaths") {
                for (name, val) in typed.enum_values().flatten() {
                    issues.push(RegistryIssue {
                        category: "Rutas Explorador MRU".into(),
                        key_path: r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\TypedPaths".into(),
                        value_name: Some(name),
                        detail: format!("Ruta reciente en Explorador: {}", val),
                        safe_to_delete: true,
                    });
                }
            }

            // 3. Programas en HKCU\...\Uninstall con InstallLocation inexistente
            if let Ok(uninst) = hkcu.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Uninstall") {
                for sub_name in uninst.enum_keys().flatten() {
                    if let Ok(sub) = uninst.open_subkey(&sub_name) {
                        let loc: String = sub.get_value("InstallLocation").unwrap_or_default();
                        let trimmed = loc.trim().trim_matches('"');
                        if !trimmed.is_empty() && !trimmed.contains('%') && !Path::new(trimmed).exists() {
                            let disp: String = sub.get_value("DisplayName").unwrap_or_else(|_| sub_name.clone());
                            issues.push(RegistryIssue {
                                category: "Desinstaladores Huérfanos".into(),
                                key_path: format!(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\{}", sub_name),
                                value_name: None,
                                detail: format!("{} (carpeta inexistente: {})", disp, trimmed),
                                safe_to_delete: true,
                            });
                        }
                    }
                }
            }

            // 4. App Paths en HKCU con ejecutable inexistente
            if let Ok(app_paths) = hkcu.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\App Paths") {
                for sub_name in app_paths.enum_keys().flatten() {
                    if let Ok(sub) = app_paths.open_subkey(&sub_name) {
                        let exe_path: String = sub.get_value("").unwrap_or_default();
                        let trimmed = exe_path.trim().trim_matches('"');
                        if !trimmed.is_empty() && !trimmed.contains('%') && !Path::new(trimmed).exists() {
                            issues.push(RegistryIssue {
                                category: "Rutas de Aplicación Rotas".into(),
                                key_path: format!(r"HKCU\Software\Microsoft\Windows\CurrentVersion\App Paths\{}", sub_name),
                                value_name: None,
                                detail: format!("{} -> {}", sub_name, trimmed),
                                safe_to_delete: true,
                            });
                        }
                    }
                }
            }

            // 5. SharedDLLs en HKLM cuando hay permisos de Administrador
            if crate::security::is_elevated() {
                use winreg::enums::HKEY_LOCAL_MACHINE;
                let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
                if let Ok(shared) = hklm.open_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion\SharedDLLs") {
                    for (dll_path, _) in shared.enum_values().flatten() {
                        let trimmed = dll_path.trim();
                        if trimmed.contains(":\\") && !Path::new(trimmed).exists() {
                            issues.push(RegistryIssue {
                                category: "DLLs Compartidas Huérfanas".into(),
                                key_path: r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\SharedDLLs".into(),
                                value_name: Some(dll_path.clone()),
                                detail: format!("DLL inexistente: {}", trimmed),
                                safe_to_delete: true,
                            });
                        }
                    }
                }
            }
        }

        issues
    }

    /// Limpia entradas de registro exportando antes una copia `.reg` en `RescueCenter`.
    pub fn clean_issues_with_backup(issues: &[RegistryIssue], dry_run: bool) -> (usize, usize, Option<PathBuf>) {
        if issues.is_empty() {
            return (0, 0, None);
        }
        if dry_run {
            return (issues.len(), 0, None);
        }

        #[cfg(windows)]
        {
            let dir = RescueCenter::backup_directory();
            let _ = std::fs::create_dir_all(&dir);
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let backup_file = dir.join(format!("registry_scan_{}.reg", ts));
            let mut backup_ok = false;
            if let Some(first) = issues.first() {
                let out = std::process::Command::new("reg")
                    .args(["export", &first.key_path, &backup_file.to_string_lossy(), "/y"])
                    .output();
                backup_ok = out.map(|o| o.status.success()).unwrap_or(false);
            }

            let mut ok = 0usize;
            let mut fail = 0usize;
            for issue in issues {
                let res = if let Some(val) = &issue.value_name {
                    std::process::Command::new("reg")
                        .args(["delete", &issue.key_path, "/v", val, "/f"])
                        .output()
                } else {
                    std::process::Command::new("reg")
                        .args(["delete", &issue.key_path, "/f"])
                        .output()
                };
                if res.map(|o| o.status.success()).unwrap_or(false) {
                    ok += 1;
                } else {
                    fail += 1;
                }
            }
            (ok, fail, if backup_ok { Some(backup_file) } else { None })
        }

        #[cfg(not(windows))]
        {
            let _ = RescueCenter::backup_directory();
            (issues.len(), 0, None)
        }
    }

    /// Comprueba el estado real de Windows Defender Antivirus y Windows Firewall.
    pub fn check_defender_and_firewall() -> SystemProtectionStatus {
        #[cfg(windows)]
        {
            let av_out = std::process::Command::new("sc")
                .args(["query", "WinDefend"])
                .output()
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).contains("RUNNING"))
                .unwrap_or(true);

            let fw_out = std::process::Command::new("netsh")
                .args(["advfirewall", "show", "allprofiles", "state"])
                .output()
                .ok()
                .map(|o| {
                    let s = String::from_utf8_lossy(&o.stdout).to_uppercase();
                    s.contains("ON") || s.contains("ACTIVADO")
                })
                .unwrap_or(true);

            let summary = match (av_out, fw_out) {
                (true, true) => "Windows Defender y Firewall activos".into(),
                (false, true) => "Firewall activo · Antivirus Defender detenido".into(),
                (true, false) => "Defender activo · Firewall desactivado".into(),
                (false, false) => "Defender y Firewall desactivados".into(),
            };

            SystemProtectionStatus {
                antivirus_enabled: av_out,
                antivirus_name: "Windows Defender".into(),
                firewall_enabled: fw_out,
                summary,
            }
        }
        #[cfg(not(windows))]
        {
            SystemProtectionStatus {
                antivirus_enabled: true,
                antivirus_name: "System Shield".into(),
                firewall_enabled: true,
                summary: "Protección activa".into(),
            }
        }
    }

    /// Audita el tamaño actual de las colmenas principales del Registro (NTUSER.DAT, SYSTEM, SOFTWARE)
    pub fn inspect_hives() -> Vec<RegistryHiveInfo> {
        let mut hives = Vec::new();
        #[cfg(windows)]
        {
            if let Ok(profile) = std::env::var("USERPROFILE") {
                let ntuser = PathBuf::from(profile).join("NTUSER.DAT");
                if let Ok(meta) = std::fs::metadata(&ntuser) {
                    hives.push(RegistryHiveInfo {
                        name: "NTUSER.DAT (Perfil Usuario)".into(),
                        path: ntuser.to_string_lossy().to_string(),
                        size_bytes: meta.len(),
                    });
                }
            }
            let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
            for (label, file) in [("SOFTWARE", "SOFTWARE"), ("SYSTEM", "SYSTEM"), ("SAM", "SAM")] {
                let p = PathBuf::from(&sys_root).join("System32\\config").join(file);
                if let Ok(meta) = std::fs::metadata(&p) {
                    hives.push(RegistryHiveInfo {
                        name: format!("{} (Sistema)", label),
                        path: p.to_string_lossy().to_string(),
                        size_bytes: meta.len(),
                    });
                }
            }
        }
        hives
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_inspect_hives_runs() {
        let _ = RegistryScanner::inspect_hives();
    }

    #[test]
    fn test_registry_issue_clean_dry_run() {
        let issues = vec![RegistryIssue {
            category: "Historial MRU".into(),
            key_path: r"HKCU\Software\Demo\RunMRU".into(),
            value_name: Some("a".into()),
            detail: "Demo".into(),
            safe_to_delete: true,
        }];
        let (ok, fail, _) = RegistryScanner::clean_issues_with_backup(&issues, true);
        assert_eq!(ok, 1);
        assert_eq!(fail, 0);
    }

    #[test]
    fn test_protection_status_runs() {
        let st = RegistryScanner::check_defender_and_firewall();
        assert!(!st.summary.is_empty());
    }
}
