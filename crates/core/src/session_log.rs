//! Registro transparente de sesiones de limpieza (inspirado en FluentCleaner)
use crate::cleaner::CleanerEngine;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanSessionRecord {
    pub timestamp_utc: String,
    pub mode: String,
    pub items_deleted: usize,
    pub bytes_freed: u64,
    pub failed_count: usize,
    pub targets_summary: Vec<String>,
}

pub struct SessionLogManager;

impl SessionLogManager {
    pub fn history_file_path() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let dir = PathBuf::from(appdata).join("RustCare");
            let _ = fs::create_dir_all(&dir);
            return dir.join("clean_history.json");
        }
        PathBuf::from(".rustcare_clean_history.json")
    }

    pub fn load_history() -> Vec<CleanSessionRecord> {
        let path = Self::history_file_path();
        let Ok(raw) = fs::read_to_string(path) else {
            return Vec::new();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn record_session(record: CleanSessionRecord) -> anyhow::Result<()> {
        let mut history = Self::load_history();
        history.insert(0, record);
        history.truncate(50);
        let path = Self::history_file_path();
        let json = serde_json::to_string_pretty(&history)?;
        fs::write(path, json)?;
        Ok(())
    }

    pub fn current_timestamp_utc() -> String {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let days = (secs / 86_400) as i64;
        let rem = secs % 86_400;
        let h = rem / 3600;
        let m = (rem % 3600) / 60;
        let s = rem % 60;
        // Conversión civil desde días Unix (Howard Hinnant)
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097) as u64;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = (yoe as i64) + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let mo = if mp < 10 { mp + 3 } else { mp - 9 };
        let y_adj = y + if mo <= 2 { 1 } else { 0 };
        format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC", y_adj, mo, d, h, m, s)
    }

    pub fn scan_result_to_json(scan: &crate::cleaner::FullScanResult) -> String {
        serde_json::to_string_pretty(scan).unwrap_or_else(|_| "{}".to_string())
    }

    pub fn export_report_text(record: &CleanSessionRecord) -> String {
        format!(
            "[{}] Modo: {} | Eliminados: {} ítems | Recuperados: {} | Fallos: {} | Objetivos: {}",
            record.timestamp_utc,
            record.mode,
            record.items_deleted,
            CleanerEngine::format_bytes(record.bytes_freed),
            record.failed_count,
            if record.targets_summary.is_empty() {
                "Ninguno".to_string()
            } else {
                record.targets_summary.join(", ")
            }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_session_record_export_text() {
        let rec = CleanSessionRecord {
            timestamp_utc: "2026-11-30 10:00:00 UTC".into(),
            mode: "CLI Silencioso".into(),
            items_deleted: 42,
            bytes_freed: 12 * 1024 * 1024,
            failed_count: 0,
            targets_summary: vec!["Temporales del Usuario".into()],
        };
        let txt = SessionLogManager::export_report_text(&rec);
        assert!(txt.contains("CLI Silencioso"));
        assert!(txt.contains("42 ítems"));
        assert!(txt.contains("Temporales del Usuario"));
    }
}
