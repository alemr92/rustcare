//! Limpiador del Almacén de Componentes de Windows (WinSxS) vía DISM Oficial
//! Elimina paquetes antiguos de Windows Update que ya han sido reemplazados, liberando de 5 a 20 GB.
use serde::{Deserialize, Serialize};
#[cfg_attr(not(windows), allow(unused_imports))]
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DismCleanupResult {
    pub success: bool,
    pub output_message: String,
    pub requires_admin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DismStatus {
    pub is_supported: bool,
    pub recommended_action: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateLeftoverStatus {
    pub windows_old_present: bool,
    pub windows_bt_present: bool,
    pub estimated_bytes: u64,
    pub warning_message: String,
}

pub struct DismEngine;

impl DismEngine {
    /// Comprueba si el sistema operativo admite la limpieza DISM de componentes
    pub fn check_status() -> DismStatus {
        #[cfg(windows)]
        {
            DismStatus {
                is_supported: true,
                recommended_action: "La limpieza de WinSxS elimina copias de seguridad de parches antiguos obsoletos.".into(),
            }
        }

        #[cfg(not(windows))]
        {
            DismStatus {
                is_supported: false,
                recommended_action: "DISM es una utilidad exclusiva del kernel de Microsoft Windows.".into(),
            }
        }
    }

    /// Ejecuta la limpieza de WinSxS usando la herramienta oficial de Microsoft (Dism.exe)
    /// Requiere permisos de administrador para ejecutar StartComponentCleanup.
    pub fn start_component_cleanup(reset_base: bool) -> DismCleanupResult {
        #[cfg(windows)]
        {
            if !crate::security::is_elevated() {
                return DismCleanupResult {
                    success: false,
                    output_message: "La limpieza profunda de WinSxS requiere ejecutar RustCare con privilegios de Administrador.".to_string(),
                    requires_admin: true,
                };
            }

            let mut args = vec!["/Online", "/Cleanup-Image", "/StartComponentCleanup"];
            if reset_base {
                args.push("/ResetBase");
            }

            let output = Command::new("Dism.exe").args(&args).output();

            match output {
                Ok(out) => {
                    let msg = String::from_utf8_lossy(&out.stdout).to_string();
                    let success = out.status.success();
                    DismCleanupResult {
                        success,
                        output_message: if success {
                            "Limpieza de almacén de componentes WinSxS completada con éxito. Se liberó espacio de actualizaciones obsoletas.".to_string()
                        } else {
                            format!("DISM finalizó con advertencias: {}", msg)
                        },
                        requires_admin: false,
                    }
                }
                Err(e) => DismCleanupResult {
                    success: false,
                    output_message: format!("Error al invocar Dism.exe: {}", e),
                    requires_admin: false,
                },
            }
        }

        #[cfg(not(windows))]
        {
            let _ = reset_base;
            DismCleanupResult {
                success: true,
                output_message: "DISM no es necesario en sistemas Unix/macOS.".to_string(),
                requires_admin: false,
            }
        }
    }

    /// Detecta carpetas residuales de actualización (`C:\Windows.old`, `C:\$WINDOWS.~BT`) estilo FluentCleaner Winsys.ini
    pub fn scan_update_leftovers() -> UpdateLeftoverStatus {
        let win_old = std::path::Path::new("C:\\Windows.old");
        let win_bt = std::path::Path::new("C:\\$WINDOWS.~BT");
        let windows_old_present = win_old.exists();
        let windows_bt_present = win_bt.exists();
        let mut estimated_bytes = 0_u64;

        for p in [win_old, win_bt] {
            if p.exists() {
                for entry in walkdir::WalkDir::new(p).max_depth(3).into_iter().flatten() {
                    if let Ok(meta) = entry.metadata() {
                        if meta.is_file() {
                            estimated_bytes = estimated_bytes.saturating_add(meta.len());
                        }
                    }
                }
            }
        }

        let warning_message = if windows_old_present || windows_bt_present {
            "Se detectaron restos de actualización de Windows. Eliminarlos es irreversible (impedirá revertir a la versión anterior).".into()
        } else {
            "No se detectaron carpetas residuales de actualización (Windows.old / $WINDOWS.~BT).".into()
        };

        UpdateLeftoverStatus {
            windows_old_present,
            windows_bt_present,
            estimated_bytes,
            warning_message,
        }
    }

    /// Elimina carpetas residuales de actualización (`C:\Windows.old`, `C:\$WINDOWS.~BT`). Requiere Administrador.
    pub fn clean_update_leftovers() -> DismCleanupResult {
        #[cfg(windows)]
        {
            if !crate::security::is_elevated() {
                return DismCleanupResult {
                    success: false,
                    output_message: "Eliminar Windows.old requiere ejecutar RustCare como Administrador.".into(),
                    requires_admin: true,
                };
            }
            let mut removed = Vec::new();
            let mut errors = Vec::new();
            for p in ["C:\\Windows.old", "C:\\$WINDOWS.~BT"] {
                let path = std::path::Path::new(p);
                if path.exists() {
                    match Command::new("cmd").args(["/C", "rd", "/s", "/q", p]).output() {
                        Ok(out) if out.status.success() => removed.push(p),
                        Ok(out) => errors.push(format!("{}: {}", p, String::from_utf8_lossy(&out.stderr).trim())),
                        Err(e) => errors.push(format!("{}: {}", p, e)),
                    }
                }
            }
            if errors.is_empty() {
                DismCleanupResult {
                    success: true,
                    output_message: if removed.is_empty() {
                        "No había carpetas residuales que eliminar.".into()
                    } else {
                        format!("Eliminado correctamente: {}", removed.join(", "))
                    },
                    requires_admin: false,
                }
            } else {
                DismCleanupResult {
                    success: false,
                    output_message: errors.join(" | "),
                    requires_admin: false,
                }
            }
        }
        #[cfg(not(windows))]
        {
            DismCleanupResult {
                success: true,
                output_message: "No aplicable fuera de Windows.".into(),
                requires_admin: false,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dism_status_structure() {
        let status = DismEngine::check_status();
        #[cfg(windows)]
        assert!(status.is_supported);
        #[cfg(not(windows))]
        assert!(!status.is_supported);
    }
}
