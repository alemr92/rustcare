//! Vista de Limpieza y Privacidad Granular - 2026 Edition
//! Inspirada en la transparencia y claridad de Roomy (Explicaciones en lenguaje humano y niveles de seguridad)
use crate::theme::RustCareTheme;
use crate::widgets::{checkbox_item, danger_button, ghost_button, neon_button};
use eframe::egui::{self, Color32, RichText, ScrollArea, Ui};
use rustcare_core::cleaner::{CleanerEngine, FullCleanResult, FullScanResult};
use rustcare_core::dism_cleanup::{DismEngine, UpdateLeftoverStatus};
use rustcare_core::rules::{CleanerConfig, RulesEngine, Winapp2Parser, Winapp2RegKey};
use rustcare_core::security::is_elevated;
use rustcare_core::session_log::{CleanSessionRecord, SessionLogManager};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanerFilterTab {
    All,
    SystemJunk,
    BrowserVacuum,
    WinSxsDism,
    EmptyFoldersShortcuts,
    SessionHistory,
}

pub struct CleanerView {
    pub config: CleanerConfig,
    pub selected_targets: std::collections::HashSet<String>,
    pub scan_result: Option<FullScanResult>,
    pub clean_result: Option<FullCleanResult>,
    pub is_scanning: bool,
    pub is_cleaning: bool,
    pub show_explanations: bool,
    pub current_tab: CleanerFilterTab,
    pub session_history: Vec<CleanSessionRecord>,
    pub update_leftovers: Option<UpdateLeftoverStatus>,
    pub confirm_delete_win_old: bool,
    pub status_note: Option<String>,
    pub winapp2_reg_keys: Vec<Winapp2RegKey>,
}

impl CleanerView {
    pub fn new(config: CleanerConfig) -> Self {
        let mut selected = std::collections::HashSet::new();
        for group in &config.groups {
            for target in &group.targets {
                let is_safe = target.safety_level == "safe" || target.safety_level == "recommended";
                let can_run = !target.requires_admin || is_elevated();
                if is_safe && can_run {
                    selected.insert(target.id.clone());
                }
            }
        }

        let reg_keys = std::fs::read_to_string("rules/winapp2.ini")
            .map(|raw| Winapp2Parser::parse_reg_keys(&raw))
            .unwrap_or_default();

        Self {
            config,
            selected_targets: selected,
            scan_result: None,
            clean_result: None,
            is_scanning: false,
            is_cleaning: false,
            show_explanations: true,
            current_tab: CleanerFilterTab::All,
            session_history: SessionLogManager::load_history(),
            update_leftovers: None,
            confirm_delete_win_old: false,
            status_note: None,
            winapp2_reg_keys: reg_keys,
        }
    }

    pub fn render(
        &mut self,
        ui: &mut Ui,
        on_scan: impl FnOnce(Vec<String>),
        on_clean: impl FnOnce(),
    ) {
        ui.horizontal(|ui| {
            ui.heading(
                RichText::new("Limpieza & Privacidad Granular")
                    .size(22.0)
                    .strong()
                    .color(RustCareTheme::TEXT_PRIMARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(res) = &self.scan_result {
                    if res.total_bytes > 0 {
                        if danger_button(ui, "Limpiar Selección", Some(140.0)).clicked() {
                            on_clean();
                        }
                    }
                }

                if neon_button(ui, "Escaneo Paralelo", Some(135.0)).clicked() {
                    let targets: Vec<String> = self.selected_targets.iter().cloned().collect();
                    on_scan(targets);
                }

                if ghost_button(ui, "Marcar Todo", Some(95.0)).clicked() {
                    for group in &self.config.groups {
                        for target in &group.targets {
                            if !target.requires_admin || is_elevated() {
                                self.selected_targets.insert(target.id.clone());
                            }
                        }
                    }
                }

                if ghost_button(ui, "Solo Seguros", Some(95.0)).clicked() {
                    self.selected_targets.clear();
                    for group in &self.config.groups {
                        for target in &group.targets {
                            let is_safe = target.safety_level == "safe" || target.safety_level == "recommended";
                            let can_run = !target.requires_admin || is_elevated();
                            if is_safe && can_run {
                                self.selected_targets.insert(target.id.clone());
                            }
                        }
                    }
                }

                if ghost_button(ui, "Desmarcar", Some(85.0)).clicked() {
                    self.selected_targets.clear();
                }
            });
        });

        ui.add_space(4.0);
        // Barra de Subpestañas Inteligentes de Limpieza
        ui.horizontal(|ui| {
            let tabs = [
                (CleanerFilterTab::All, "Todo en Paralelo"),
                (CleanerFilterTab::SystemJunk, "Basura del Sistema"),
                (CleanerFilterTab::BrowserVacuum, "Navegadores (Vacuum)"),
                (CleanerFilterTab::WinSxsDism, "WinSxS / Windows.old"),
                (CleanerFilterTab::EmptyFoldersShortcuts, "Carpetas & Accesos Rotos"),
                (CleanerFilterTab::SessionHistory, "Historial"),
            ];

            for (tab, label) in tabs {
                let is_sel = self.current_tab == tab;
                let btn_lbl = if is_sel { format!("[{}]", label) } else { label.to_string() };
                if ghost_button(ui, &btn_lbl, None).clicked() {
                    self.current_tab = tab;
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let toggle_txt = if self.show_explanations { "Ocultar Guía" } else { "Mostrar Guía" };
                if ghost_button(ui, toggle_txt, Some(105.0)).clicked() {
                    self.show_explanations = !self.show_explanations;
                }
                if ghost_button(ui, "Recargar winapp2.ini", Some(145.0)).clicked() {
                    if let Ok(new_cfg) = RulesEngine::load_cleaner_rules_with_winapp2(None) {
                        let winapp_groups = new_cfg.groups.iter().filter(|g| g.id.starts_with("winapp2")).count();
                        self.config = new_cfg;
                        self.winapp2_reg_keys = std::fs::read_to_string("rules/winapp2.ini")
                            .map(|raw| Winapp2Parser::parse_reg_keys(&raw))
                            .unwrap_or_default();
                        self.status_note = Some(if winapp_groups > 0 {
                            format!(
                                "Reglas recargadas: {} grupo(s) y {} RegKey HKCU de winapp2.ini activos.",
                                winapp_groups,
                                self.winapp2_reg_keys.len()
                            )
                        } else {
                            "Reglas base recargadas (coloca winapp2.ini en rules/winapp2.ini para importar más).".into()
                        });
                    }
                }
                if ghost_button(ui, "Descargar winapp2.ini", Some(150.0)).clicked() {
                    match Winapp2Parser::download_community_winapp2() {
                        Ok(path) => {
                            if let Ok(new_cfg) = RulesEngine::load_cleaner_rules_with_winapp2(Some(&path)) {
                                let winapp_groups = new_cfg.groups.iter().filter(|g| g.id.starts_with("winapp2")).count();
                                self.config = new_cfg;
                                self.winapp2_reg_keys = std::fs::read_to_string(&path)
                                    .map(|raw| Winapp2Parser::parse_reg_keys(&raw))
                                    .unwrap_or_default();
                                self.status_note = Some(format!(
                                    "winapp2.ini descargado: {} grupo(s) y {} RegKey HKCU cargados.",
                                    winapp_groups,
                                    self.winapp2_reg_keys.len()
                                ));
                            }
                        }
                        Err(e) => {
                            self.status_note = Some(format!("No se pudo descargar winapp2.ini: {}", e));
                        }
                    }
                }
            });
        });

        if let Some(note) = &self.status_note {
            ui.add_space(4.0);
            ui.label(RichText::new(note).small().color(RustCareTheme::ACCENT_CYAN));
        }

        ui.separator();
        ui.add_space(8.0);

        if let Some(res) = &self.scan_result {
            RustCareTheme::card_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    RustCareTheme::draw_badge(
                        ui,
                        &format!("{} Archivos Basura", res.total_files),
                        RustCareTheme::WARNING_AMBER,
                        Color32::from_rgba_unmultiplied(245, 158, 11, 25),
                    );
                    RustCareTheme::draw_badge(
                        ui,
                        &format!("{} Recuperables", CleanerEngine::format_bytes(res.total_bytes)),
                        RustCareTheme::ACCENT_CYAN,
                        Color32::from_rgba_unmultiplied(56, 189, 248, 25),
                    );
                });
            });
            ui.add_space(8.0);
        }

        if let Some(clean_res) = &self.clean_result {
            RustCareTheme::card_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    RustCareTheme::draw_badge(
                        ui,
                        &format!("{} Liberados", CleanerEngine::format_bytes(clean_res.total_bytes_freed)),
                        RustCareTheme::SUCCESS_GREEN,
                        Color32::from_rgba_unmultiplied(16, 185, 129, 25),
                    );
                    RustCareTheme::draw_badge(
                        ui,
                        &format!("{} Archivos Eliminados", clean_res.total_files_deleted),
                        RustCareTheme::TEXT_PRIMARY,
                        Color32::from_rgba_unmultiplied(148, 163, 184, 25),
                    );
                });
            });
            ui.add_space(8.0);
        }

        ScrollArea::vertical().show(ui, |ui| {
            if self.current_tab == CleanerFilterTab::SessionHistory {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Historial Transparente de Limpiezas")
                            .size(16.0)
                            .strong()
                            .color(RustCareTheme::ACCENT_CYAN),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ghost_button(ui, "Actualizar", Some(95.0)).clicked() {
                            self.session_history = SessionLogManager::load_history();
                        }
                        if !self.session_history.is_empty() && ghost_button(ui, "Exportar informe", Some(135.0)).clicked() {
                            let lines: Vec<String> = self.session_history.iter().map(SessionLogManager::export_report_text).collect();
                            let out_path = SessionLogManager::history_file_path().with_file_name("clean_report.txt");
                            if std::fs::write(&out_path, lines.join("\n")).is_ok() {
                                self.status_note = Some(format!("Informe exportado en: {}", out_path.display()));
                            }
                        }
                    });
                });
                ui.add_space(6.0);
                if self.session_history.is_empty() {
                    RustCareTheme::card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new("Aún no hay sesiones de limpieza registradas. Al limpiar desde la GUI o con --clean-silent se guardará aquí cada detalle.")
                                .color(RustCareTheme::TEXT_MUTED),
                        );
                    });
                } else {
                    for rec in &self.session_history {
                        RustCareTheme::card_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&rec.timestamp_utc).strong().color(RustCareTheme::TEXT_PRIMARY));
                                RustCareTheme::draw_badge(
                                    ui,
                                    &rec.mode,
                                    RustCareTheme::ACCENT_CYAN,
                                    Color32::from_rgba_unmultiplied(56, 189, 248, 25),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · {} ítems",
                                            CleanerEngine::format_bytes(rec.bytes_freed),
                                            rec.items_deleted
                                        ))
                                        .strong()
                                        .color(RustCareTheme::SUCCESS_GREEN),
                                    );
                                });
                            });
                            if !rec.targets_summary.is_empty() {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!("Categorías: {}", rec.targets_summary.join(", ")))
                                        .small()
                                        .color(RustCareTheme::TEXT_MUTED),
                                );
                            }
                        });
                        ui.add_space(6.0);
                    }
                }
                return;
            }

            if self.current_tab == CleanerFilterTab::WinSxsDism {
                RustCareTheme::card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("Auditoría de Restos de Actualización (Windows.old / $WINDOWS.~BT)")
                                    .size(14.0)
                                    .strong()
                                    .color(RustCareTheme::TEXT_PRIMARY),
                            );
                            if let Some(st) = &self.update_leftovers {
                                let col = if st.windows_old_present || st.windows_bt_present {
                                    RustCareTheme::WARNING_AMBER
                                } else {
                                    RustCareTheme::SUCCESS_GREEN
                                };
                                ui.label(RichText::new(&st.warning_message).small().color(col));
                                if st.estimated_bytes > 0 {
                                    ui.label(
                                        RichText::new(format!(
                                            "Tamaño estimado detectado: {}",
                                            CleanerEngine::format_bytes(st.estimated_bytes)
                                        ))
                                        .small()
                                        .color(RustCareTheme::ACCENT_CYAN),
                                    );
                                }
                            } else {
                                ui.label(
                                    RichText::new("Comprueba si existen carpetas de instalaciones anteriores de Windows.")
                                        .small()
                                        .color(RustCareTheme::TEXT_MUTED),
                                );
                            }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ghost_button(ui, "Comprobar Windows.old", Some(175.0)).clicked() {
                                self.update_leftovers = Some(DismEngine::scan_update_leftovers());
                                self.confirm_delete_win_old = false;
                            }
                            if let Some(st) = &self.update_leftovers {
                                if st.windows_old_present || st.windows_bt_present {
                                    if self.confirm_delete_win_old {
                                        if ghost_button(ui, "Cancelar", Some(85.0)).clicked() {
                                            self.confirm_delete_win_old = false;
                                        }
                                        if danger_button(ui, "Confirmar borrado", Some(140.0)).clicked() {
                                            let res = DismEngine::clean_update_leftovers();
                                            self.status_note = Some(res.output_message);
                                            self.confirm_delete_win_old = false;
                                            self.update_leftovers = Some(DismEngine::scan_update_leftovers());
                                        }
                                    } else if danger_button(ui, "Eliminar Windows.old", Some(155.0)).clicked() {
                                        self.confirm_delete_win_old = true;
                                    }
                                }
                            }
                        });
                    });
                });
                ui.add_space(6.0);
            }

            if (self.current_tab == CleanerFilterTab::All || self.current_tab == CleanerFilterTab::SystemJunk)
                && !self.winapp2_reg_keys.is_empty()
            {
                RustCareTheme::card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Claves de Registro winapp2.ini ({} claves HKCU detectadas)",
                                    self.winapp2_reg_keys.len()
                                ))
                                .size(13.5)
                                .strong()
                                .color(RustCareTheme::TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new("Se exportará automáticamente una copia .reg en el Centro de Rescate antes de limpiar.")
                                    .small()
                                    .color(RustCareTheme::TEXT_MUTED),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if danger_button(ui, "Limpiar RegKey (con .reg)", Some(175.0)).clicked() {
                                let (ok, fail, backup) = Winapp2Parser::clean_reg_keys_with_backup(&self.winapp2_reg_keys, false);
                                let bkp_msg = backup
                                    .map(|p| format!(" · Backup: {}", p.display()))
                                    .unwrap_or_default();
                                self.status_note = Some(format!(
                                    "Registro winapp2: {} limpiadas, {} omitidas/fallo{}.",
                                    ok, fail, bkp_msg
                                ));
                            }
                        });
                    });
                });
                ui.add_space(6.0);
            }

            for group in &self.config.groups {
                let show_group = match self.current_tab {
                    CleanerFilterTab::All => true,
                    CleanerFilterTab::SessionHistory => false,
                    CleanerFilterTab::SystemJunk => {
                        let n = group.name.to_lowercase();
                        n.contains("sistema") || n.contains("windows") || n.contains("temp") || n.contains("shader") || n.contains("caché") || n.contains("cache")
                    }
                    CleanerFilterTab::BrowserVacuum => {
                        let n = group.name.to_lowercase();
                        n.contains("navegador") || n.contains("browser") || n.contains("chrome") || n.contains("edge") || n.contains("sqlite")
                    }
                    CleanerFilterTab::WinSxsDism => {
                        let n = group.name.to_lowercase();
                        n.contains("winsxs") || n.contains("dism") || n.contains("actualiz") || n.contains("paquete")
                    }
                    CleanerFilterTab::EmptyFoldersShortcuts => {
                        let n = group.name.to_lowercase();
                        n.contains("carpeta") || n.contains("acceso") || n.contains("directo") || n.contains("huérfan") || n.contains("vaci")
                    }
                };
                if !show_group {
                    continue;
                }

                ui.add_space(10.0);
                ui.label(
                    RichText::new(&group.name)
                        .size(16.0)
                        .strong()
                        .color(RustCareTheme::ACCENT_CYAN),
                );
                ui.label(
                    RichText::new(&group.description)
                        .small()
                        .color(RustCareTheme::TEXT_MUTED),
                );
                ui.add_space(6.0);

                RustCareTheme::card_frame().show(ui, |ui| {
                    for target in &group.targets {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                let mut is_checked = self.selected_targets.contains(&target.id);
                                if checkbox_item(ui, &mut is_checked, &target.name).changed() {
                                    if is_checked {
                                        self.selected_targets.insert(target.id.clone());
                                    } else {
                                        self.selected_targets.remove(&target.id);
                                    }
                                }

                                // Insignia de seguridad estilo Roomy
                                match target.safety_level.as_str() {
                                    "safe" => {
                                        RustCareTheme::draw_badge(
                                            ui,
                                            "Seguro",
                                            RustCareTheme::ACCENT_EMERALD,
                                            Color32::from_rgba_unmultiplied(16, 185, 129, 25),
                                        );
                                    }
                                    "recommended" => {
                                        RustCareTheme::draw_badge(
                                            ui,
                                            "Recomendado",
                                            RustCareTheme::ACCENT_CYAN,
                                            Color32::from_rgba_unmultiplied(56, 189, 248, 25),
                                        );
                                    }
                                    _ => {
                                        RustCareTheme::draw_badge(
                                            ui,
                                            "Opcional",
                                            RustCareTheme::ACCENT_AMBER,
                                            Color32::from_rgba_unmultiplied(245, 158, 11, 25),
                                        );
                                    }
                                }

                                if target.requires_admin {
                                    RustCareTheme::draw_badge(
                                        ui,
                                        "Admin",
                                        RustCareTheme::ACCENT_AMBER,
                                        Color32::from_rgba_unmultiplied(245, 158, 11, 25),
                                    );
                                }

                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if let Some(res) = &self.scan_result {
                                        if let Some(tr) = res.targets.iter().find(|t| t.target_id == target.id) {
                                            if tr.skipped_unprivileged {
                                                RustCareTheme::draw_badge(
                                                    ui,
                                                    "Omitido (Requiere Admin)",
                                                    RustCareTheme::TEXT_DIM,
                                                    Color32::from_rgba_unmultiplied(100, 116, 139, 25),
                                                );
                                            } else {
                                                let badge_color = if tr.total_bytes > 0 {
                                                    RustCareTheme::WARNING_AMBER
                                                } else {
                                                    RustCareTheme::TEXT_DIM
                                                };
                                                RustCareTheme::draw_badge(
                                                    ui,
                                                    &format!(
                                                        "{} ({} archivos)",
                                                        CleanerEngine::format_bytes(tr.total_bytes),
                                                        tr.file_count
                                                    ),
                                                    badge_color,
                                                    Color32::from_rgba_unmultiplied(245, 158, 11, 20),
                                                );
                                            }
                                        }
                                    } else {
                                        ui.label(
                                            RichText::new(&target.description)
                                                .small()
                                                .color(RustCareTheme::TEXT_MUTED),
                                        );
                                    }
                                });
                            });

                            // Ficha explicativa en lenguaje claro estilo Roomy (desplegable con el botón de Guía)
                            if self.show_explanations && (!target.why_it_exists.is_empty() || !target.safe_to_delete_reason.is_empty()) {
                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    ui.add_space(26.0);
                                    ui.vertical(|ui| {
                                        if !target.why_it_exists.is_empty() {
                                            ui.label(
                                                RichText::new(format!("Por que existe: {}", target.why_it_exists))
                                                    .size(11.0)
                                                    .color(RustCareTheme::TEXT_MUTED),
                                            );
                                        }
                                        if !target.safe_to_delete_reason.is_empty() {
                                            ui.label(
                                                RichText::new(format!("Seguridad: {}", target.safe_to_delete_reason))
                                                    .size(11.0)
                                                    .color(RustCareTheme::ACCENT_TEAL),
                                            );
                                        }
                                    });
                                });
                                ui.add_space(4.0);
                            }
                        });
                        ui.separator();
                    }
                });
            }
        });
    }
}
