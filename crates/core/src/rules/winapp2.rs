//! Parser compatible con definiciones comunitarias `winapp2.ini` (estilo FluentCleaner / CCleaner)
use crate::rules::cleaner::{CleanerRuleGroup, CleanerTarget};
use std::collections::BTreeMap;

pub struct Winapp2Parser;

impl Winapp2Parser {
    /// Parsea el contenido de un archivo `winapp2.ini` y lo convierte en grupos de limpieza seguros de RustCare.
    pub fn parse_str(content: &str) -> Vec<CleanerRuleGroup> {
        let mut sections: BTreeMap<String, Vec<CleanerTarget>> = BTreeMap::new();
        let mut current_name: Option<String> = None;
        let mut current_section = String::from("Aplicaciones (winapp2.ini)");
        let mut current_detect_file: Option<String> = None;
        let mut current_file_keys: Vec<(String, String)> = Vec::new();

        let flush_entry = |name_opt: &Option<String>,
                           section: &str,
                           detect_file: &Option<String>,
                           file_keys: &[(String, String)],
                           out: &mut BTreeMap<String, Vec<CleanerTarget>>| {
            let Some(name) = name_opt else {
                return;
            };
            if file_keys.is_empty() {
                return;
            }
            // Si hay DetectFile y no existe en disco (sin comodines), omitimos la regla para no mostrar apps no instaladas
            if let Some(df) = detect_file {
                if !df.contains('*') && !df.contains('?') {
                    if let Some(expanded) = crate::cleaner::CleanerEngine::expand_env_path(df) {
                        if !expanded.exists() {
                            return;
                        }
                    }
                }
            }

            let base_id = name
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
                .collect::<String>();

            let list = out.entry(section.to_string()).or_default();
            for (idx, (key, val)) in file_keys.iter().enumerate() {
                let parts: Vec<&str> = val.split('|').collect();
                if parts.is_empty() {
                    continue;
                }
                let raw_path = parts[0].trim();
                if raw_path.is_empty() {
                    continue;
                }
                let raw_pattern = parts.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()).unwrap_or("*.*");
                let recursive = parts
                    .iter()
                    .skip(2)
                    .any(|flag| flag.eq_ignore_ascii_case("RECURSE") || flag.eq_ignore_ascii_case("REMOVESELF"));

                let patterns: Vec<String> = raw_pattern
                    .split(';')
                    .map(|p| p.trim().to_string())
                    .filter(|p| !p.is_empty())
                    .collect();

                let upper = raw_path.to_ascii_uppercase();
                let requires_admin = upper.contains("%WINDIR%")
                    || upper.contains("%SYSTEMROOT%")
                    || upper.contains("%PROGRAMDATA%")
                    || upper.contains("C:\\WINDOWS");

                list.push(CleanerTarget {
                    id: format!("winapp2_{}_{}", base_id, idx + 1),
                    name: if file_keys.len() > 1 {
                        format!("{} ({})", name, key)
                    } else {
                        name.clone()
                    },
                    path: raw_path.to_string(),
                    recursive,
                    patterns: if patterns.is_empty() {
                        vec!["*".to_string()]
                    } else {
                        patterns
                    },
                    description: format!("Regla comunitaria winapp2.ini ({})", section),
                    requires_admin,
                    safety_level: "recommended".to_string(),
                    why_it_exists: format!("Definición importada de winapp2.ini para {}.", name),
                    safe_to_delete_reason: "Caché o residuo temporal clasificado por la comunidad winapp2.".to_string(),
                });
            }
        };

        for raw_line in content.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') && line.len() > 2 {
                flush_entry(
                    &current_name,
                    &current_section,
                    &current_detect_file,
                    &current_file_keys,
                    &mut sections,
                );
                current_name = Some(line[1..line.len() - 1].trim().to_string());
                current_section = String::from("Aplicaciones (winapp2.ini)");
                current_detect_file = None;
                current_file_keys.clear();
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let key = k.trim();
                let val = v.trim();
                if key.eq_ignore_ascii_case("Section") && !val.is_empty() {
                    current_section = format!("winapp2: {}", val);
                } else if key.eq_ignore_ascii_case("DetectFile") {
                    current_detect_file = Some(val.to_string());
                } else if key.to_ascii_lowercase().starts_with("filekey") {
                    current_file_keys.push((key.to_string(), val.to_string()));
                }
            }
        }

        flush_entry(
            &current_name,
            &current_section,
            &current_detect_file,
            &current_file_keys,
            &mut sections,
        );

        sections
            .into_iter()
            .map(|(sec_name, targets)| {
                let id = sec_name
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
                    .collect::<String>();
                CleanerRuleGroup {
                    id,
                    name: sec_name,
                    description: "Reglas importadas desde formato estándar winapp2.ini".to_string(),
                    targets,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_winapp2_ini_sample() {
        let sample = r#"
; Comentario winapp2
[Discord Cache*]
Section=Internet
FileKey1=%AppData%\discord\Cache|*.tmp;*.log|RECURSE
FileKey2=%AppData%\discord\Code Cache|*.*|RECURSE

[Windows Residual Logs*]
Section=Windows
FileKey1=%WinDir%\Logs\CBS|*.log
"#;
        let groups = Winapp2Parser::parse_str(sample);
        assert_eq!(groups.len(), 2);

        let internet = groups.iter().find(|g| g.name.contains("Internet")).unwrap();
        assert_eq!(internet.targets.len(), 2);
        assert!(internet.targets[0].recursive);
        assert_eq!(internet.targets[0].patterns, vec!["*.tmp", "*.log"]);
        assert!(!internet.targets[0].requires_admin);

        let windows = groups.iter().find(|g| g.name.contains("Windows")).unwrap();
        assert_eq!(windows.targets.len(), 1);
        assert!(windows.targets[0].requires_admin);
        assert!(!windows.targets[0].recursive);
    }
}
