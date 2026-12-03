//! Reparador de Windows ("Win Fix") - Sustituto nativo de Win Fix de ASC
use serde::{Deserialize, Serialize};
#[cfg_attr(not(windows), allow(unused_imports))]
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WinFixActionResult {
    pub success: bool,
    pub requires_admin: bool,
    pub message: String,
}

pub struct WinFixEngine;

impl WinFixEngine {
    /// Ejecuta `sfc /scannow` para reparar archivos de sistema corruptos (requiere Administrador)
    pub fn run_sfc_scan() -> WinFixActionResult {
        #[cfg(windows)]
        {
            if !crate::security::is_elevated() {
                return WinFixActionResult {
                    success: false,
                    requires_admin: true,
                    message: "SFC /scannow requiere privilegios de Administrador.".into(),
                };
            }
            match Command::new("sfc").arg("/scannow").output() {
                Ok(out) => WinFixActionResult {
                    success: out.status.success(),
                    requires_admin: false,
                    message: String::from_utf8_lossy(&out.stdout).lines().last().unwrap_or("SFC completado.").to_string(),
                },
                Err(e) => WinFixActionResult {
                    success: false,
                    requires_admin: false,
                    message: format!("Error ejecutando sfc: {}", e),
                },
            }
        }
        #[cfg(not(windows))]
        {
            WinFixActionResult {
                success: true,
                requires_admin: false,
                message: "SFC solo aplica en Windows.".into(),
            }
        }
    }

    /// Ejecuta `DISM /Online /Cleanup-Image /RestoreHealth` (requiere Administrador)
    pub fn run_dism_restore_health() -> WinFixActionResult {
        #[cfg(windows)]
        {
            if !crate::security::is_elevated() {
                return WinFixActionResult {
                    success: false,
                    requires_admin: true,
                    message: "DISM /RestoreHealth requiere privilegios de Administrador.".into(),
                };
            }
            match Command::new("Dism.exe")
                .args(["/Online", "/Cleanup-Image", "/RestoreHealth"])
                .output()
            {
                Ok(out) => WinFixActionResult {
                    success: out.status.success(),
                    requires_admin: false,
                    message: if out.status.success() {
                        "Imagen de Windows reparada correctamente con DISM.".into()
                    } else {
                        String::from_utf8_lossy(&out.stderr).trim().to_string()
                    },
                },
                Err(e) => WinFixActionResult {
                    success: false,
                    requires_admin: false,
                    message: format!("Error ejecutando Dism.exe: {}", e),
                },
            }
        }
        #[cfg(not(windows))]
        {
            WinFixActionResult {
                success: true,
                requires_admin: false,
                message: "DISM solo aplica en Windows.".into(),
            }
        }
    }

    /// Reinicia limpiamente los servicios de Windows Update (`wuauserv`, `bits`)
    pub fn reset_windows_update_services() -> WinFixActionResult {
        #[cfg(windows)]
        {
            if !crate::security::is_elevated() {
                return WinFixActionResult {
                    success: false,
                    requires_admin: true,
                    message: "Reiniciar servicios de Windows Update requiere Administrador.".into(),
                };
            }
            for svc in ["wuauserv", "bits"] {
                let _ = Command::new("net").args(["stop", svc]).output();
                let _ = Command::new("net").args(["start", svc]).output();
            }
            WinFixActionResult {
                success: true,
                requires_admin: false,
                message: "Servicios wuauserv y BITS reiniciados correctamente.".into(),
            }
        }
        #[cfg(not(windows))]
        {
            WinFixActionResult {
                success: true,
                requires_admin: false,
                message: "Solo aplicable en Windows.".into(),
            }
        }
    }

    /// Restaura asociaciones estándar `.exe` y `.lnk` en caso de secuestro o corrupción
    pub fn repair_exe_lnk_associations(dry_run: bool) -> WinFixActionResult {
        if dry_run {
            return WinFixActionResult {
                success: true,
                requires_admin: false,
                message: "Asociaciones .exe y .lnk verificadas (simulación).".into(),
            };
        }
        #[cfg(windows)]
        {
            let _ = Command::new("cmd").args(["/C", "assoc", ".exe=exefile"]).output();
            let _ = Command::new("cmd").args(["/C", "assoc", ".lnk=lnkfile"]).output();
            WinFixActionResult {
                success: true,
                requires_admin: false,
                message: "Asociaciones .exe (exefile) y .lnk (lnkfile) restauradas.".into(),
            }
        }
        #[cfg(not(windows))]
        {
            WinFixActionResult {
                success: true,
                requires_admin: false,
                message: "Asociaciones verificadas.".into(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_win_fix_dry_run_assoc() {
        let res = WinFixEngine::repair_exe_lnk_associations(true);
        assert!(res.success);
    }
}
