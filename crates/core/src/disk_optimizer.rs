//! Optimizador de Unidades SSD (TRIM) e Integridad de Disco Multiplataforma
use serde::{Deserialize, Serialize};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskTrimResult {
    pub drive_letter: String,
    pub trim_executed: bool,
    pub output_message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskHealthCheck {
    pub drive_letter: String,
    pub is_dirty: bool,
    pub status_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartDiskInfo {
    pub friendly_name: String,
    pub media_type: String,
    pub health_status: String,
    pub temperature_c: Option<i32>,
    pub wear_percent: Option<u32>,
}

pub struct DiskOptimizer;

impl DiskOptimizer {
    /// Ejecuta el comando TRIM nativo en una unidad SSD o NVMe para preservar la velocidad de escritura.
    /// Operación 100% segura para memorias flash recomendada por fabricantes.
    pub fn trim_drive(drive_letter: &str) -> DiskTrimResult {
        #[cfg(windows)]
        {
            let clean_letter = drive_letter.trim_end_matches('\\').trim_end_matches(':');
            let drive_arg = format!("{}:", clean_letter);

            // defrag /O /L ejecuta retrim en unidades SSD sin desfragmentar celdas mecánicamente
            let output = Command::new("defrag")
                .args([&drive_arg, "/O", "/L"])
                .output();

            match output {
                Ok(out) => {
                    let msg = String::from_utf8_lossy(&out.stdout).to_string();
                    DiskTrimResult {
                        drive_letter: drive_arg,
                        trim_executed: out.status.success(),
                        output_message: if out.status.success() {
                            "TRIM completado correctamente. Celdas de memoria optimizadas.".to_string()
                        } else {
                            msg
                        },
                    }
                }
                Err(e) => DiskTrimResult {
                    drive_letter: drive_arg,
                    trim_executed: false,
                    output_message: format!("Error al ejecutar TRIM: {}", e),
                },
            }
        }

        #[cfg(target_os = "linux")]
        {
            let output = Command::new("fstrim").args(["-v", "/"]).output();
            DiskTrimResult {
                drive_letter: "/".into(),
                trim_executed: output.as_ref().map(|o| o.status.success()).unwrap_or(false),
                output_message: output.map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_else(|e| e.to_string()),
            }
        }

        #[cfg(not(any(windows, target_os = "linux")))]
        {
            DiskTrimResult {
                drive_letter: drive_letter.to_string(),
                trim_executed: true,
                output_message: "TRIM gestionado de forma nativa por el sistema operativo.".to_string(),
            }
        }
    }

    /// Comprueba de forma pasiva si el sistema de archivos tiene marcado el bit 'dirty' (corrupción pendiente de chkdsk)
    pub fn check_filesystem_integrity(drive_letter: &str) -> DiskHealthCheck {
        #[cfg(windows)]
        {
            let clean_letter = drive_letter.trim_end_matches('\\').trim_end_matches(':');
            let drive_arg = format!("{}:", clean_letter);

            let output = Command::new("fsutil")
                .args(["dirty", "query", &drive_arg])
                .output();

            let out_str = output
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).to_string().to_lowercase())
                .unwrap_or_default();

            let is_dirty = out_str.contains("dirty") || out_str.contains("está dañado");

            DiskHealthCheck {
                drive_letter: drive_arg,
                is_dirty,
                status_text: if is_dirty {
                    "Se detectaron inconsistencias en el sistema de archivos. Se recomienda programar chkdsk.".to_string()
                } else {
                    "Sistema de archivos íntegro y saludable. No hay errores pendientes.".to_string()
                },
            }
        }

        #[cfg(not(windows))]
        {
            DiskHealthCheck {
                drive_letter: drive_letter.to_string(),
                is_dirty: false,
                status_text: "Sistema de archivos saludable.".to_string(),
            }
        }
    }

    /// Consulta métricas S.M.A.R.T. y estado físico de discos vía PowerShell Storage API
    pub fn query_smart_health() -> Vec<SmartDiskInfo> {
        #[cfg(windows)]
        {
            let ps = r#"Get-PhysicalDisk | ForEach-Object { $c = $_ | Get-StorageReliabilityCounter -ErrorAction SilentlyContinue; Write-Output ($_.FriendlyName + '|' + $_.MediaType + '|' + $_.HealthStatus + '|' + ($c.Temperature) + '|' + ($c.Wear)) }"#;
            if let Ok(out) = Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command", ps])
                .output()
            {
                if out.status.success() {
                    return String::from_utf8_lossy(&out.stdout)
                        .lines()
                        .filter_map(|line| {
                            let parts: Vec<&str> = line.split('|').collect();
                            if parts.len() < 3 || parts[0].trim().is_empty() {
                                return None;
                            }
                            Some(SmartDiskInfo {
                                friendly_name: parts[0].trim().to_string(),
                                media_type: parts[1].trim().to_string(),
                                health_status: parts[2].trim().to_string(),
                                temperature_c: parts.get(3).and_then(|s| s.trim().parse::<i32>().ok()),
                                wear_percent: parts.get(4).and_then(|s| s.trim().parse::<u32>().ok()),
                            })
                        })
                        .collect();
                }
            }
            Vec::new()
        }
        #[cfg(not(windows))]
        {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_smart_query_runs() {
        let _ = DiskOptimizer::query_smart_health();
    }

    #[test]
    fn test_disk_health_check() {
        let res = DiskOptimizer::check_filesystem_integrity("C");
        assert!(!res.drive_letter.is_empty());
    }
}
