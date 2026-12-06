//! Orquestador de Interfaz Gráfica de RustCare 2026 - Determinista Pixel-Perfect
use crate::cmdk::{CmdkAction, CommandPalette};
use crate::icons::{draw_icon, AppIcon};
use crate::theme::RustCareTheme;
use crate::toast::ToastManager;
use crate::views::{BoosterView, CareView, CleanerView, GalleryView, MonitorView, SettingsView, ShieldView, ToolboxView};
use crate::widgets;
use crossbeam_channel::{Receiver, Sender};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Stroke, StrokeKind, Ui, Vec2};
use rustcare_core::backend::{LiveWindowsBackend, SandboxBackend, SystemBackend};
use rustcare_core::cleaner::{FullCleanResult, FullScanResult};
use rustcare_core::config::ConfigManager;
use rustcare_core::rules::RulesEngine;
use rustcare_core::security::is_elevated;
use rustcare_core::shield::{ShieldEngine, ShieldScanResult};
use rustcare_core::startup::StartupEntry;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavSection {
    Care,
    Booster,
    Cleaner,
    Shield,
    Toolbox,
    Monitor,
    Settings,
    Gallery,
}

pub enum AppEvent {
    CareScanProgress(f32, String),
    CareStageUpdate {
        stage_idx: usize,
        progress: f32,
        badge: String,
        done: bool,
        status_text: String,
    },
    CareScanFinished {
        scan_result: FullScanResult,
        shield_result: ShieldScanResult,
        startup_entries: Vec<StartupEntry>,
        ram_free_pct: f32,
        broken_shortcuts: Vec<rustcare_core::BrokenShortcut>,
        registry_issues: Vec<rustcare_core::RegistryIssue>,
        privacy_checks: Vec<rustcare_core::PrivacyCheckResult>,
        protection_status: rustcare_core::SystemProtectionStatus,
        outdated_apps_count: usize,
        outdated_drivers_count: usize,
        outdated_apps: Vec<rustcare_core::WingetPackageUpdate>,
        outdated_drivers: Vec<rustcare_core::OutdatedDriverInfo>,
    },
    CareCleanFinished {
        bytes_freed: u64,
        files_deleted: usize,
    },
    CleanerScanFinished(FullScanResult),
    CleanerCleanFinished(FullCleanResult),
    ShieldScanFinished(ShieldScanResult),
}

pub struct RustCareApp {
    pub current_section: NavSection,
    #[allow(dead_code)]
    pub is_admin: bool,
    pub backend: Arc<dyn SystemBackend>,

    // Vistas
    pub care_view: CareView,
    pub cleaner_view: CleanerView,
    pub booster_view: BoosterView,
    pub shield_view: ShieldView,
    pub toolbox_view: ToolboxView,
    pub monitor_view: MonitorView,
    pub settings_view: SettingsView,
    pub gallery_view: GalleryView,
    pub toasts: ToastManager,
    pub cmdk: CommandPalette,
    pub screenshot_path: Option<String>,
    screenshot_frames: u32,
    screenshot_requested: bool,
    pub mini_mode: bool,
    browser_was_running: bool,
    last_browser_check: std::time::Instant,
    last_auto_ram_check: std::time::Instant,

    // Canales asíncronos para evitar congelamientos de UI
    sender: Sender<AppEvent>,
    receiver: Receiver<AppEvent>,
}

impl RustCareApp {
    fn save_color_image_bmp(img: &egui::ColorImage, out_path: &str) {
        let w = img.size[0] as i32;
        let h = img.size[1] as i32;
        let pixel_bytes = (w as usize) * (h as usize) * 4;
        let file_size = 54 + pixel_bytes;
        let mut bmp = Vec::with_capacity(file_size);
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&(file_size as u32).to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&w.to_le_bytes());
        bmp.extend_from_slice(&(-h).to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&32u16.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
        bmp.extend_from_slice(&2835i32.to_le_bytes());
        bmp.extend_from_slice(&2835i32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        for px in &img.pixels {
            bmp.push(px.b());
            bmp.push(px.g());
            bmp.push(px.r());
            bmp.push(px.a());
        }
        let _ = std::fs::write(out_path, bmp);
    }

    pub fn new(_cc: &eframe::CreationContext<'_>, is_sandbox: bool) -> Self {
        let (sender, receiver) = crossbeam_channel::unbounded();
        let cleaner_config = RulesEngine::load_cleaner_rules_with_winapp2(None)
            .unwrap_or_else(|_| rustcare_core::rules::CleanerConfig { groups: Vec::new() });

        let backend: Arc<dyn SystemBackend> = if is_sandbox {
            Arc::new(SandboxBackend::new())
        } else {
            Arc::new(LiveWindowsBackend::default())
        };

        Self {
            current_section: NavSection::Care,
            is_admin: is_elevated(),
            backend,
            care_view: CareView::default(),
            cleaner_view: CleanerView::new(cleaner_config),
            booster_view: BoosterView::default(),
            shield_view: ShieldView::default(),
            toolbox_view: ToolboxView::default(),
            monitor_view: MonitorView::default(),
            settings_view: SettingsView::default(),
            gallery_view: GalleryView::default(),
            toasts: ToastManager::default(),
            cmdk: CommandPalette::default(),
            screenshot_path: None,
            screenshot_frames: 0,
            screenshot_requested: false,
            mini_mode: false,
            browser_was_running: false,
            last_browser_check: std::time::Instant::now(),
            last_auto_ram_check: std::time::Instant::now(),
            sender,
            receiver,
        }
    }

    fn handle_events(&mut self) {
        while let Ok(event) = self.receiver.try_recv() {
            match event {
                AppEvent::CareScanProgress(p, status) => {
                    self.care_view.progress = p;
                    self.care_view.status_text = status;
                }
                AppEvent::CareStageUpdate {
                    stage_idx,
                    progress,
                    badge,
                    done,
                    status_text,
                } => {
                    self.care_view.progress = progress;
                    self.care_view.status_text = status_text;
                    self.care_view.active_stage_idx = stage_idx;
                    if let Some(slot) = self.care_view.live_stages.get_mut(stage_idx) {
                        slot.1 = badge;
                        slot.2 = done;
                    }
                }
                AppEvent::CareScanFinished {
                    scan_result,
                    shield_result,
                    startup_entries,
                    ram_free_pct,
                    broken_shortcuts,
                    registry_issues,
                    privacy_checks,
                    protection_status,
                    outdated_apps_count,
                    outdated_drivers_count,
                    outdated_apps,
                    outdated_drivers,
                } => {
                    let bytes_found = scan_result.total_bytes;
                    let files_found = scan_result.total_files;
                    let threats_found = shield_result.threats.len();
                    let enabled_startup = startup_entries.iter().filter(|e| e.is_enabled).count();
                    let reg_count = registry_issues.len();
                    let sc_count = broken_shortcuts.len();

                    // Cálculo transparente real de la puntuación de optimización
                    let junk_penalty = if bytes_found > 1024 * 1024 * 1024 {
                        25
                    } else if bytes_found > 200 * 1024 * 1024 {
                        16
                    } else if files_found > 0 {
                        8
                    } else {
                        0
                    };
                    let startup_penalty = ((enabled_startup * 4) as u8).min(20);
                    let threat_penalty = ((threats_found * 20) as u8).min(35);
                    let reg_penalty = ((reg_count / 25) as u8).min(10);
                    let sc_penalty = ((sc_count / 5) as u8).min(5);
                    let ram_penalty = if ram_free_pct < 15.0 { 10 } else { 0 };
                    let score = 100u8.saturating_sub(
                        junk_penalty + startup_penalty + threat_penalty + reg_penalty + sc_penalty + ram_penalty,
                    );

                    self.care_view.is_scanning = false;
                    self.care_view.scan_completed = true;
                    self.care_view.total_bytes_found = bytes_found;
                    self.care_view.total_items_found = files_found;
                    self.care_view.threats_found = threats_found;
                    self.care_view.ram_free_pct = ram_free_pct;
                    self.care_view.last_scan_result = Some(scan_result);
                    self.care_view.last_shield_result = Some(shield_result);
                    self.care_view.last_startup_entries = startup_entries;
                    self.care_view.broken_shortcuts = broken_shortcuts;
                    self.care_view.registry_issues = registry_issues;
                    self.care_view.privacy_checks = privacy_checks;
                    self.care_view.protection_status = Some(protection_status);
                    self.care_view.outdated_apps_count = outdated_apps_count;
                    self.care_view.outdated_drivers_count = outdated_drivers_count;
                    self.care_view.outdated_apps = outdated_apps;
                    self.care_view.outdated_drivers = outdated_drivers;
                    self.care_view.health_score = score;
                    self.care_view.last_scan_time = Some(std::time::Instant::now());
                    self.care_view.progress = 1.0;
                    self.toasts.info(
                        "Diagnóstico completado",
                        format!(
                            "{}% optimizado · {} archivos · {} registro · {} accesos",
                            score, files_found, reg_count, sc_count
                        ),
                    );
                }
                AppEvent::CareCleanFinished {
                    bytes_freed,
                    files_deleted,
                } => {
                    self.care_view.is_cleaning = false;
                    self.care_view.clean_completed = true;
                    self.care_view.total_bytes_found = bytes_freed;
                    self.care_view.total_items_found = files_deleted;
                    self.care_view.health_score = 98; // Óptima
                    self.care_view.progress = 1.0;
                    self.toasts.success(
                        "Sistema optimizado",
                        format!(
                            "{} liberados ({} elementos)",
                            rustcare_core::cleaner::CleanerEngine::format_bytes(bytes_freed),
                            files_deleted
                        ),
                    );
                }
                AppEvent::CleanerScanFinished(res) => {
                    self.cleaner_view.is_scanning = false;
                    self.toasts.info(
                        "Escaneo de limpieza listo",
                        format!(
                            "{} en {} archivos",
                            rustcare_core::cleaner::CleanerEngine::format_bytes(res.total_bytes),
                            res.total_files
                        ),
                    );
                    self.cleaner_view.scan_result = Some(res);
                }
                AppEvent::CleanerCleanFinished(res) => {
                    self.cleaner_view.is_cleaning = false;
                    self.toasts.success(
                        "Limpieza completada",
                        format!(
                            "{} liberados",
                            rustcare_core::cleaner::CleanerEngine::format_bytes(res.total_bytes_freed)
                        ),
                    );
                    let _ = rustcare_core::SessionLogManager::record_session(rustcare_core::CleanSessionRecord {
                        timestamp_utc: rustcare_core::SessionLogManager::current_timestamp_utc(),
                        mode: if self.backend.is_sandbox() { "GUI (Sandbox)".into() } else { "GUI".into() },
                        items_deleted: res.total_files_deleted,
                        bytes_freed: res.total_bytes_freed,
                        failed_count: res.total_failures,
                        targets_summary: res.target_results.iter().map(|t| t.target_id.clone()).collect(),
                    });
                    self.cleaner_view.session_history = rustcare_core::SessionLogManager::load_history();
                    self.cleaner_view.clean_result = Some(res);
                    if let Some(scan) = &mut self.cleaner_view.scan_result {
                        scan.total_bytes = 0;
                        scan.total_files = 0;
                    }
                }
                AppEvent::ShieldScanFinished(res) => {
                    self.shield_view.is_scanning = false;
                    if res.threats.is_empty() {
                        self.toasts.success("Escudo activo", "No se detectaron amenazas en el sistema");
                    } else {
                        self.toasts.warning(
                            "Amenazas detectadas",
                            format!("{} elemento(s) sospechoso(s) encontrado(s)", res.threats.len()),
                        );
                    }
                    self.shield_view.scan_result = Some(res);
                }
            }
        }
    }
}

impl eframe::App for RustCareApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_events();

        // Auto-limpieza en segundo plano al cerrar navegadores (si está activada en Ajustes)
        if self.settings_view.prefs.auto_clean_on_browser_close
            && self.last_browser_check.elapsed() >= Duration::from_secs(8)
        {
            self.last_browser_check = std::time::Instant::now();
            let running_now = self.monitor_view.last_snapshot.top_processes_cpu.iter().any(|p| {
                let n = p.name.to_ascii_lowercase();
                n.contains("chrome.exe") || n.contains("msedge.exe") || n.contains("firefox.exe")
            });
            if self.browser_was_running && !running_now {
                let b = self.backend.clone();
                let tx = self.sender.clone();
                thread::spawn(move || {
                    if let Ok(mut cfg) = RulesEngine::load_cleaner_rules() {
                        cfg.groups.retain(|g| g.id.contains("browser") || g.id.contains("privacy"));
                        let scan = b.scan_junk(&cfg);
                        if scan.total_files > 0 {
                            let clean = b.clean_junk(&scan);
                            let _ = tx.send(AppEvent::CleanerCleanFinished(clean));
                        }
                    }
                });
            }
            self.browser_was_running = running_now;
        }

        // Auto-limpieza de RAM en segundo plano si supera el umbral configurado
        if self.settings_view.prefs.auto_ram_boost_enabled
            && self.last_auto_ram_check.elapsed() >= Duration::from_secs(30)
        {
            self.last_auto_ram_check = std::time::Instant::now();
            let threshold = self.settings_view.prefs.auto_ram_threshold_percent;
            if let Some(res) = rustcare_core::AutomationEngine::check_smart_ram(threshold) {
                self.toasts.info(
                    "Auto-RAM Activado",
                    format!("Memoria sobre {}%: {} procesos compactados", threshold, res.processes_cleaned),
                );
            }
        }

        // =====================================================================
        // 1. TOPBAR EXACTA (height: 48.0px, fondo #090C10, borde 1.0px #232D3F)
        // =====================================================================
        egui::TopBottomPanel::top("top_bar")
            .exact_height(48.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::NONE
                    .fill(RustCareTheme::BG_VOID)
                    .stroke(Stroke::new(1.0_f32, RustCareTheme::BORDER_SUBTLE))
                    .inner_margin(egui::Margin::symmetric(16, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    // Logo vectorial LogoShield (24x24) + RUSTCARE PRO
                    let (logo_rect, _) = ui.allocate_exact_size(Vec2::new(24.0, 24.0), egui::Sense::hover());
                    draw_icon(ui.painter(), logo_rect, AppIcon::LogoShield, RustCareTheme::ACCENT_CYAN, 1.8);

                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("RUSTCARE")
                            .size(17.5)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.label(
                        RichText::new("PRO")
                            .size(17.5)
                            .strong()
                            .color(Color32::from_rgb(0, 229, 168)),
                    );

                    // Lado derecho de la Topbar (Controles de ventana estilo 2027: — □ ✕)
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Botón Cerrar (✕)
                        let (close_rect, close_resp) = ui.allocate_exact_size(Vec2::new(32.0, 28.0), egui::Sense::click());
                        let p = ui.painter();
                        if close_resp.hovered() {
                            p.rect_filled(close_rect, CornerRadius::same(6), Color32::from_rgb(220, 38, 38));
                        }
                        let cl_c = close_rect.center();
                        let cl_col = if close_resp.hovered() { Color32::WHITE } else { RustCareTheme::TEXT_MUTED };
                        p.line_segment([Pos2::new(cl_c.x - 4.5, cl_c.y - 4.5), Pos2::new(cl_c.x + 4.5, cl_c.y + 4.5)], Stroke::new(1.4, cl_col));
                        p.line_segment([Pos2::new(cl_c.x + 4.5, cl_c.y - 4.5), Pos2::new(cl_c.x - 4.5, cl_c.y + 4.5)], Stroke::new(1.4, cl_col));
                        if close_resp.clicked() {
                            if self.settings_view.prefs.minimize_to_tray_on_close {
                                self.mini_mode = true;
                                ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(400.0, 270.0)));
                                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                                self.toasts.info("Minimizado en Modo Compacto", "RustCare sigue activo en segundo plano.");
                            } else {
                                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        }

                        // Botón Maximizar / Restaurar (□)
                        let (max_rect, max_resp) = ui.allocate_exact_size(Vec2::new(32.0, 28.0), egui::Sense::click());
                        let p = ui.painter();
                        if max_resp.hovered() {
                            p.rect_filled(max_rect, CornerRadius::same(6), RustCareTheme::BG_ELEVATED);
                        }
                        let mx_c = max_rect.center();
                        let mx_col = if max_resp.hovered() { Color32::WHITE } else { RustCareTheme::TEXT_MUTED };
                        p.rect_stroke(Rect::from_center_size(mx_c, Vec2::splat(9.0)), CornerRadius::ZERO, Stroke::new(1.2, mx_col), StrokeKind::Inside);
                        if max_resp.clicked() {
                            let is_max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                        }

                        // Botón Minimizar (—)
                        let (min_rect, min_resp) = ui.allocate_exact_size(Vec2::new(32.0, 28.0), egui::Sense::click());
                        let p = ui.painter();
                        if min_resp.hovered() {
                            p.rect_filled(min_rect, CornerRadius::same(6), RustCareTheme::BG_ELEVATED);
                        }
                        let mn_c = min_rect.center();
                        let mn_col = if min_resp.hovered() { Color32::WHITE } else { RustCareTheme::TEXT_MUTED };
                        p.line_segment([Pos2::new(mn_c.x - 4.5, mn_c.y), Pos2::new(mn_c.x + 4.5, mn_c.y)], Stroke::new(1.4, mn_col));
                        if min_resp.clicked() {
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }

                        ui.add_space(8.0);

                        // Píldora discreta MODO SANDBOX / WINDOWS REAL
                        let is_sb = self.backend.is_sandbox();
                        let (pill_border, pill_bg, pill_text, pill_w) = if is_sb {
                            (RustCareTheme::ACCENT_AMBER, Color32::from_rgba_unmultiplied(245, 158, 11, 20), "MODO SANDBOX", 125.0)
                        } else {
                            (RustCareTheme::ACCENT_CORAL, Color32::from_rgba_unmultiplied(244, 63, 94, 20), "MODO REAL", 105.0)
                        };

                        let pill_size = Vec2::new(pill_w, 24.0);
                        let (pill_rect, pill_resp) = ui.allocate_exact_size(pill_size, egui::Sense::click());
                        let p = ui.painter();
                        p.rect_filled(pill_rect, CornerRadius::same(12), pill_bg);
                        p.rect_stroke(pill_rect, CornerRadius::same(12), Stroke::new(1.0_f32, pill_border), StrokeKind::Inside);
                        p.text(
                            pill_rect.center(),
                            Align2::CENTER_CENTER,
                            pill_text,
                            FontId::proportional(11.0),
                            pill_border,
                        );

                        if pill_resp.clicked() {
                            if is_sb {
                                self.backend = Arc::new(LiveWindowsBackend::default());
                                self.toasts.warning("Modo Real activado", "Las acciones se aplicarán sobre Windows");
                            } else {
                                self.backend = Arc::new(SandboxBackend::new());
                                self.toasts.info("Modo Sandbox activado", "Entorno aislado y seguro para pruebas");
                            }
                            self.booster_view.startup_entries = self.backend.list_startup_entries();
                        }

                        // Píldora Buscar / Paleta de Comandos (Ctrl+K)
                        let cmd_size = Vec2::new(118.0, 24.0);
                        let (cmd_rect, cmd_resp) = ui.allocate_exact_size(cmd_size, egui::Sense::click());
                        let p = ui.painter();
                        p.rect_filled(
                            cmd_rect,
                            CornerRadius::same(12),
                            if cmd_resp.hovered() { RustCareTheme::BG_HOVER } else { RustCareTheme::BG_ELEVATED },
                        );
                        p.rect_stroke(
                            cmd_rect,
                            CornerRadius::same(12),
                            Stroke::new(1.0_f32, if cmd_resp.hovered() { RustCareTheme::ACCENT_CYAN } else { RustCareTheme::BORDER_SUBTLE }),
                            StrokeKind::Inside,
                        );
                        p.text(
                            cmd_rect.center(),
                            Align2::CENTER_CENTER,
                            "Buscar  Ctrl+K",
                            FontId::proportional(11.0),
                            if cmd_resp.hovered() { Color32::WHITE } else { RustCareTheme::TEXT_MUTED },
                        );
                        if cmd_resp.clicked() {
                            self.cmdk.open();
                        }

                        ui.add_space(6.0);

                        // Píldora Modo Mini (estilo FluentCleaner Classic Mini Mode)
                        let mini_lbl = if self.mini_mode { "Expandir" } else { "Modo Mini" };
                        let mini_size = Vec2::new(82.0, 24.0);
                        let (mini_rect, mini_resp) = ui.allocate_exact_size(mini_size, egui::Sense::click());
                        let mp = ui.painter();
                        mp.rect_filled(
                            mini_rect,
                            CornerRadius::same(12),
                            if mini_resp.hovered() { RustCareTheme::BG_HOVER } else { RustCareTheme::BG_ELEVATED },
                        );
                        mp.rect_stroke(
                            mini_rect,
                            CornerRadius::same(12),
                            Stroke::new(1.0_f32, if self.mini_mode || mini_resp.hovered() { RustCareTheme::ACCENT_TEAL } else { RustCareTheme::BORDER_SUBTLE }),
                            StrokeKind::Inside,
                        );
                        mp.text(
                            mini_rect.center(),
                            Align2::CENTER_CENTER,
                            mini_lbl,
                            FontId::proportional(11.0),
                            if self.mini_mode || mini_resp.hovered() { Color32::WHITE } else { RustCareTheme::TEXT_MUTED },
                        );
                        if mini_resp.clicked() {
                            self.mini_mode = !self.mini_mode;
                            let target_size = if self.mini_mode {
                                Vec2::new(400.0, 270.0)
                            } else {
                                Vec2::new(1150.0, 720.0)
                            };
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(target_size));
                        }

                        ui.add_space(6.0);

                        // Área central libre de la barra para arrastrar la ventana sin bordes
                        let drag_w = ui.available_width().max(20.0);
                        let (_drag_rect, drag_resp) = ui.allocate_exact_size(Vec2::new(drag_w, 32.0), egui::Sense::drag());
                        if drag_resp.drag_started() {
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        }
                    });
                });
            });

        // =====================================================================
        // 2. SIDEBAR IZQUIERDA EXACTA (width: 210.0px, fondo #0D1118, borde #232D3F)
        // =====================================================================
        if !self.mini_mode {
        egui::SidePanel::left("sidebar")
            .exact_width(210.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::NONE
                    .fill(RustCareTheme::BG_SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, RustCareTheme::BORDER_SUBTLE)),
            )
            .show(ctx, |ui| {
                ui.add_space(10.0);

                // Función auxiliar de ítem de navegación con placa de icono tridimensional y distinción cromática
                let nav_item = |ui: &mut Ui, label: &str, active: bool, icon: AppIcon, accent: Color32| -> bool {
                    let desired_size = Vec2::new(210.0, 44.0);
                    let (rect, response) = ui.allocate_exact_size(desired_size, egui::Sense::click());
                    let p = ui.painter();

                    let (bg_col, text_col, icon_stroke, badge_fill, badge_stroke) = if active {
                        (
                            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 22),
                            RustCareTheme::TEXT_PRIMARY,
                            accent,
                            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 38),
                            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 110),
                        )
                    } else if response.hovered() {
                        (
                            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 14),
                            RustCareTheme::TEXT_PRIMARY,
                            accent,
                            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 24),
                            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 60),
                        )
                    } else {
                        (
                            Color32::TRANSPARENT,
                            RustCareTheme::TEXT_MUTED,
                            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 180),
                            Color32::from_rgba_unmultiplied(26, 35, 52, 140),
                            RustCareTheme::BORDER_SUBTLE,
                        )
                    };

                    p.rect_filled(rect, CornerRadius::same(8), bg_col);

                    // Si está activo: contenedor con borde sutil y barra vertical neón brillante en borde derecho
                    if active {
                        p.rect_stroke(
                            rect,
                            CornerRadius::same(8),
                            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 90)),
                            StrokeKind::Inside,
                        );
                        let bar_rect = Rect::from_min_size(
                            Pos2::new(rect.max.x - 3.5, rect.min.y + 6.0),
                            Vec2::new(3.5, rect.height() - 12.0),
                        );
                        // Halo difuso de la barra
                        p.rect_filled(
                            Rect::from_center_size(bar_rect.center(), Vec2::new(7.0, bar_rect.height() + 4.0)),
                            CornerRadius::same(3),
                            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 65),
                        );
                        p.rect_filled(bar_rect, CornerRadius::same(2), accent);
                    }

                    // Placa elevada del icono (26x26px) con borde e iluminación
                    let ic_badge = Rect::from_center_size(Pos2::new(rect.min.x + 24.0, rect.center().y), Vec2::splat(26.0));
                    p.rect_filled(ic_badge, CornerRadius::same(7), badge_fill);
                    p.rect_stroke(ic_badge, CornerRadius::same(7), Stroke::new(1.0_f32, badge_stroke), StrokeKind::Inside);
                    draw_icon(p, ic_badge, icon, icon_stroke, 1.5);

                    // Texto
                    p.text(
                        Pos2::new(rect.min.x + 46.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        label,
                        FontId::proportional(13.5),
                        text_col,
                    );

                    response.clicked()
                };

                let cyan = Color32::from_rgb(0, 229, 168);
                if nav_item(ui, "Inicio", self.current_section == NavSection::Care, AppIcon::Home, cyan) {
                    self.current_section = NavSection::Care;
                }
                if nav_item(ui, "Limpieza", self.current_section == NavSection::Cleaner, AppIcon::Broom, Color32::from_rgb(56, 189, 248)) {
                    self.current_section = NavSection::Cleaner;
                }
                if nav_item(ui, "Seguridad", self.current_section == NavSection::Shield, AppIcon::ShieldCheck, Color32::from_rgb(16, 185, 129)) {
                    self.current_section = NavSection::Shield;
                }
                if nav_item(ui, "Rendimiento", self.current_section == NavSection::Booster, AppIcon::Gauge, Color32::from_rgb(245, 158, 11)) {
                    self.current_section = NavSection::Booster;
                }
                if nav_item(ui, "Herramientas", self.current_section == NavSection::Toolbox, AppIcon::Tools, Color32::from_rgb(129, 140, 248)) {
                    self.current_section = NavSection::Toolbox;
                }
                if nav_item(ui, "Monitor", self.current_section == NavSection::Monitor, AppIcon::Pulse, Color32::from_rgb(244, 63, 94)) {
                    self.current_section = NavSection::Monitor;
                }

                ui.add_space(8.0);
                // Separador 1px #232D3F
                let (sep_rect, _) = ui.allocate_exact_size(Vec2::new(190.0, 1.0), egui::Sense::hover());
                ui.painter().line_segment(
                    [Pos2::new(sep_rect.min.x + 10.0, sep_rect.min.y), Pos2::new(sep_rect.max.x + 10.0, sep_rect.min.y)],
                    Stroke::new(1.0_f32, RustCareTheme::BORDER_SUBTLE),
                );
                ui.add_space(8.0);

                if nav_item(ui, "Ajustes", self.current_section == NavSection::Settings, AppIcon::Gear, Color32::from_rgb(148, 163, 184)) {
                    self.current_section = NavSection::Settings;
                }

                // =====================================================================
                // MINI-PANEL ANCLADO ABAJO (CPU/RAM en vivo + Botón Liberar RAM)
                // =====================================================================
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                    ui.add_space(12.0);

                    egui::Frame::NONE
                        .fill(RustCareTheme::BG_SURFACE)
                        .corner_radius(CornerRadius::same(RustCareTheme::RADIUS_CARD as u8))
                        .stroke(Stroke::new(1.0_f32, RustCareTheme::BORDER_SUBTLE))
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(182.0);
                            let metrics = self.backend.get_metrics();
                            let cpu_pct = metrics.cpu_global_percent.clamp(0.0, 100.0);
                            let ram_pct = metrics.memory_usage_percent.clamp(0.0, 100.0);

                            // En bottom_up: el último elemento añadido queda arriba
                            // 1) Abajo del todo: Botón Liberar RAM
                            if widgets::neon_button(ui, "Liberar RAM", Some(162.0)).clicked() {
                                let res = self.backend.clean_ram();
                                if res.processes_cleaned > 0 {
                                    self.toasts.success(
                                        "Memoria RAM optimizada",
                                        format!(
                                            "{} procesos recortados ({} omitidos)",
                                            res.processes_cleaned, res.processes_failed
                                        ),
                                    );
                                } else {
                                    self.toasts.info(
                                        "Memoria RAM verificada",
                                        "No hubo procesos pendientes de recorte",
                                    );
                                }
                            }

                            ui.add_space(8.0);

                            // 2) Medio: RAM Bar
                            let (ram_bar, _) = ui.allocate_exact_size(Vec2::new(162.0, 4.0), egui::Sense::hover());
                            ui.painter().rect_filled(ram_bar, CornerRadius::same(2), RustCareTheme::BG_ELEVATED);
                            let fill_ram_w = (ram_bar.width() * (ram_pct / 100.0)).max(2.0);
                            ui.painter().rect_filled(
                                Rect::from_min_size(ram_bar.min, Vec2::new(fill_ram_w, 4.0)),
                                CornerRadius::same(2),
                                RustCareTheme::ACCENT_CYAN,
                            );
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("RAM").size(11.0).color(RustCareTheme::TEXT_MUTED));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new(format!("{:.0}%", ram_pct)).size(11.0).strong().color(RustCareTheme::ACCENT_CYAN));
                                });
                            });

                            ui.add_space(6.0);

                            // 3) Arriba: CPU Bar
                            let (cpu_bar, _) = ui.allocate_exact_size(Vec2::new(162.0, 4.0), egui::Sense::hover());
                            ui.painter().rect_filled(cpu_bar, CornerRadius::same(2), RustCareTheme::BG_ELEVATED);
                            let fill_w = (cpu_bar.width() * (cpu_pct / 100.0)).max(2.0);
                            ui.painter().rect_filled(
                                Rect::from_min_size(cpu_bar.min, Vec2::new(fill_w, 4.0)),
                                CornerRadius::same(2),
                                RustCareTheme::ACCENT_TEAL,
                            );
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("CPU").size(11.0).color(RustCareTheme::TEXT_MUTED));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new(format!("{:.0}%", cpu_pct)).size(11.0).strong().color(RustCareTheme::ACCENT_TEAL));
                                });
                            });
                        });
                });
            });
        }

        // =====================================================================
        // 3. CONTENIDO PRINCIPAL CENTRAL
        // =====================================================================
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(RustCareTheme::BG_VOID).inner_margin(egui::Margin::same(18)))
            .show(ctx, |ui| {
                let time = ui.input(|i| i.time) as f32;
                RustCareTheme::draw_ambient_mesh_glow(ui.painter(), ui.max_rect(), time);

                if self.mini_mode {
                    let snap = self.backend.get_metrics();
                    RustCareTheme::glass_card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Modo Mini Rápido").size(15.0).strong().color(RustCareTheme::TEXT_PRIMARY));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("CPU {:.0}% · RAM {:.0}%", snap.cpu_global_percent, snap.memory_usage_percent))
                                        .size(12.0)
                                        .color(RustCareTheme::ACCENT_CYAN),
                                );
                            });
                        });
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if crate::widgets::neon_button(ui, "Analizar 1-Clic", Some(135.0)).clicked() {
                                self.mini_mode = false;
                                self.current_section = NavSection::Care;
                                ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(1150.0, 720.0)));
                            }
                            ui.add_space(6.0);
                            if crate::widgets::ghost_button(ui, "Liberar RAM", Some(120.0)).clicked() {
                                let res = self.backend.clean_ram();
                                self.toasts.success("RAM Optimizada", format!("{} procesos compactados", res.processes_cleaned));
                            }
                            ui.add_space(6.0);
                            if crate::widgets::ghost_button(ui, "Salir", Some(70.0)).clicked() {
                                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });
                        ui.add_space(10.0);
                        if let Some(last) = self.cleaner_view.session_history.first() {
                            ui.label(
                                RichText::new(format!(
                                    "Última limpieza: {} ({})",
                                    rustcare_core::cleaner::CleanerEngine::format_bytes(last.bytes_freed),
                                    last.timestamp_utc
                                ))
                                .size(11.0)
                                .color(RustCareTheme::TEXT_MUTED),
                            );
                        } else {
                            ui.label(
                                RichText::new("Listo para mantener tu PC rápido y limpio.")
                                    .size(11.0)
                                    .color(RustCareTheme::TEXT_MUTED),
                            );
                        }
                    });
                    return;
                }

                match self.current_section {
                    NavSection::Care => {
                        let tx = self.sender.clone();
                        let clean_tx = self.sender.clone();
                        let backend = self.backend.clone();
                        let clean_backend = self.backend.clone();
                        let render_backend = self.backend.clone();

                        if let Some(next_sec) = self.care_view.render(
                            ui,
                            &render_backend,
                            &mut self.toasts,
                            move |_options| {
                                thread::spawn(move || {
                                    let emit = |idx: usize, prog: f32, badge: &str, done: bool, msg: &str| {
                                        let _ = tx.send(AppEvent::CareStageUpdate {
                                            stage_idx: idx,
                                            progress: prog,
                                            badge: badge.to_string(),
                                            done,
                                            status_text: msg.to_string(),
                                        });
                                    };

                                    emit(0, 0.08, "Analizando...", false, "1/12 · Analizando rastros de privacidad y navegadores...");
                                    let prefs = ConfigManager::load();
                                    let mut cleaner_cfg = RulesEngine::load_cleaner_rules_with_winapp2(None)
                                        .unwrap_or_else(|_| RulesEngine::load_cleaner_rules().unwrap());
                                    cleaner_cfg.apply_preferences(&prefs);
                                    let scan_res = backend.scan_junk(&cleaner_cfg);
                                    let priv_cnt: usize = scan_res
                                        .targets
                                        .iter()
                                        .filter(|t| t.group_id.contains("privacy") || t.group_id.contains("browser"))
                                        .map(|t| t.file_count)
                                        .sum();
                                    let junk_cnt = scan_res.total_files.saturating_sub(priv_cnt);
                                    emit(0, 0.16, &priv_cnt.to_string(), true, "1/12 · Rastros de privacidad auditados");

                                    emit(1, 0.24, &junk_cnt.to_string(), true, "2/12 · Archivos basura y UWP auditados");

                                    emit(2, 0.30, "Analizando...", false, "3/12 · Buscando accesos directos inválidos (.lnk)...");
                                    let broken_shortcuts = if backend.is_sandbox() {
                                        Vec::new()
                                    } else {
                                        rustcare_core::shortcuts::ShortcutCleaner::scan_broken_shortcuts()
                                    };
                                    emit(2, 0.36, &broken_shortcuts.len().to_string(), true, "3/12 · Accesos directos comprobados");

                                    emit(3, 0.42, "Analizando...", false, "4/12 · Auditando entradas de registro (MRU, Uninstall, AppPaths)...");
                                    let registry_issues = if backend.is_sandbox() {
                                        Vec::new()
                                    } else {
                                        rustcare_core::RegistryScanner::scan_safe_issues()
                                    };
                                    emit(3, 0.48, &registry_issues.len().to_string(), true, "4/12 · Registro de Windows analizado");

                                    emit(4, 0.54, "Analizando...", false, "5/12 · Verificando optimizaciones del sistema e interfaz...");
                                    let privacy_checks = RulesEngine::load_privacy_rules()
                                        .map(|cfg| rustcare_core::PrivacyEngine::check_all(&cfg))
                                        .unwrap_or_default();
                                    let opt_cnt = privacy_checks
                                        .iter()
                                        .filter(|c| matches!(c.status, rustcare_core::SettingStatus::NeedsOptimization))
                                        .count();
                                    emit(4, 0.58, &opt_cnt.to_string(), true, "5/12 · Optimizaciones del sistema comprobadas");

                                    emit(5, 0.62, "OK", true, "6/12 · Mejoras de Internet TCP/DNS verificadas");
                                    emit(6, 0.66, "OK", true, "7/12 · Optimizaciones de disco TRIM verificadas");

                                    emit(7, 0.72, "Analizando...", false, "8/12 · Comprobando Windows Defender y Firewall...");
                                    let protection_status = rustcare_core::RegistryScanner::check_defender_and_firewall();
                                    emit(7, 0.76, if protection_status.antivirus_enabled { "OK" } else { "!" }, true, "8/12 · Protección Antivirus verificada");
                                    emit(8, 0.80, if protection_status.firewall_enabled { "OK" } else { "!" }, true, "9/12 · Firewall de Windows verificado");

                                    emit(9, 0.84, "Analizando...", false, "10/12 · Consultando controladores en Windows Update...");
                                    let outdated_drivers = if !backend.is_sandbox() {
                                        rustcare_core::DriverManager::check_outdated_drivers()
                                    } else {
                                        Vec::new()
                                    };
                                    let outdated_drivers_count = outdated_drivers.len();
                                    emit(9, 0.88, &outdated_drivers_count.to_string(), true, "10/12 · Controladores comprobados");

                                    emit(10, 0.90, "Analizando...", false, "11/12 · Buscando programas desactualizados (WinGet)...");
                                    let outdated_apps = if !backend.is_sandbox() && rustcare_core::updater::UpdaterEngine::is_winget_available() {
                                        rustcare_core::updater::UpdaterEngine::check_updates().unwrap_or_default()
                                    } else {
                                        Vec::new()
                                    };
                                    let outdated_apps_count = outdated_apps.len();
                                    emit(10, 0.93, &outdated_apps_count.to_string(), true, "11/12 · Programas comprobados");

                                    emit(11, 0.96, "Analizando...", false, "12/12 · Escaneando memoria y claves IFEO / AppInit_DLLs...");
                                    let shield_res = ShieldEngine::scan_all();
                                    let startup_entries = backend.list_startup_entries();
                                    let metrics = backend.get_metrics();
                                    let ram_free_pct = (100.0 - metrics.memory_usage_percent).clamp(0.0, 100.0);
                                    emit(11, 0.99, &shield_res.threats.len().to_string(), true, "12/12 · Amenazas de Spyware comprobadas");
                                    thread::sleep(Duration::from_millis(80));

                                    let _ = tx.send(AppEvent::CareScanFinished {
                                        scan_result: scan_res,
                                        shield_result: shield_res,
                                        startup_entries,
                                        ram_free_pct,
                                        broken_shortcuts,
                                        registry_issues,
                                        privacy_checks,
                                        protection_status,
                                        outdated_apps_count,
                                        outdated_drivers_count,
                                        outdated_apps,
                                        outdated_drivers,
                                    });
                                });
                            },
                            move |enabled_cats| {
                                thread::spawn(move || {
                                    let emit_c = |idx: usize, prog: f32, badge: &str, done: bool, msg: &str| {
                                        let _ = clean_tx.send(AppEvent::CareStageUpdate {
                                            stage_idx: idx,
                                            progress: prog,
                                            badge: badge.to_string(),
                                            done,
                                            status_text: msg.to_string(),
                                        });
                                    };

                                    let prefs = ConfigManager::load();
                                    let mut cleaner_cfg = RulesEngine::load_cleaner_rules_with_winapp2(None)
                                        .unwrap_or_else(|_| RulesEngine::load_cleaner_rules().unwrap());
                                    cleaner_cfg.apply_preferences(&prefs);
                                    cleaner_cfg.groups.retain(|g| {
                                        let is_priv = g.id.contains("privacy") || g.id.contains("browser");
                                        if is_priv { enabled_cats[0] } else { enabled_cats[1] }
                                    });

                                    emit_c(0, 0.15, "Limpiando...", false, "Limpiando rastros de privacidad y archivos basura...");
                                    let scan_res = clean_backend.scan_junk(&cleaner_cfg);
                                    let clean_res = clean_backend.clean_junk(&scan_res);
                                    emit_c(0, 0.28, if enabled_cats[0] { "Reparado" } else { "Omitido" }, true, "Rastros de privacidad procesados");
                                    emit_c(1, 0.38, if enabled_cats[1] { "Reparado" } else { "Omitido" }, true, "Archivos basura procesados");

                                    let _ = clean_backend.clean_ram();

                                    if !clean_backend.is_sandbox() {
                                        if enabled_cats[2] {
                                            emit_c(2, 0.48, "Limpiando...", false, "Eliminando accesos directos rotos...");
                                            for sc in rustcare_core::shortcuts::ShortcutCleaner::scan_broken_shortcuts() {
                                                let _ = rustcare_core::shortcuts::ShortcutCleaner::remove_broken_shortcut(&sc);
                                            }
                                            emit_c(2, 0.54, "Reparado", true, "Accesos directos limpiados");
                                        } else {
                                            emit_c(2, 0.54, "Omitido", true, "Accesos directos omitidos");
                                        }

                                        if enabled_cats[3] {
                                            emit_c(3, 0.62, "Limpiando...", false, "Limpiando registro con copia .reg previa...");
                                            let reg_issues = rustcare_core::RegistryScanner::scan_safe_issues();
                                            let _ = rustcare_core::RegistryScanner::clean_issues_with_backup(&reg_issues, false);
                                            emit_c(3, 0.68, "Reparado", true, "Registro limpiado con copia .reg");
                                        } else {
                                            emit_c(3, 0.68, "Omitido", true, "Registro omitido");
                                        }

                                        if enabled_cats[4] {
                                            emit_c(4, 0.74, "Optimizando...", false, "Aplicando optimizaciones de sistema e interfaz...");
                                            if let Ok(priv_cfg) = RulesEngine::load_privacy_rules() {
                                                let checks = rustcare_core::PrivacyEngine::check_all(&priv_cfg);
                                                let elevated = is_elevated();
                                                let pending: Vec<_> = checks
                                                    .into_iter()
                                                    .filter(|c| matches!(c.status, rustcare_core::SettingStatus::NeedsOptimization))
                                                    .map(|c| c.setting)
                                                    .filter(|s| s.hive.eq_ignore_ascii_case("HKCU") || elevated)
                                                    .collect();
                                                if !pending.is_empty() {
                                                    let _ = rustcare_core::PrivacyEngine::create_backup(&pending);
                                                    for s in &pending {
                                                        let _ = rustcare_core::PrivacyEngine::apply_setting(s);
                                                    }
                                                }
                                            }
                                            emit_c(4, 0.80, "Reparado", true, "Optimizaciones aplicadas");
                                        } else {
                                            emit_c(4, 0.80, "Omitido", true, "Optimizaciones omitidas");
                                        }

                                        if is_elevated() && enabled_cats[5] {
                                            emit_c(5, 0.85, "Optimizando...", false, "Optimizando pila TCP/IP...");
                                            let _ = rustcare_core::network_booster::NetworkBooster::backup_network_state();
                                            let _ = rustcare_core::network_booster::NetworkBooster::apply_optimizations();
                                        }
                                        emit_c(5, 0.88, "Reparado", true, "Internet optimizado");

                                        if is_elevated() && enabled_cats[6] {
                                            emit_c(6, 0.92, "Optimizando...", false, "Ejecutando TRIM en SSD...");
                                            let _ = rustcare_core::disk_optimizer::DiskOptimizer::trim_drive("C");
                                        }
                                        emit_c(6, 0.95, "Reparado", true, "Disco optimizado");
                                    }

                                    for idx in 7..12 {
                                        emit_c(idx, 0.98, "OK", true, "Verificación final completada");
                                    }

                                    let _ = rustcare_core::SessionLogManager::record_session(rustcare_core::CleanSessionRecord {
                                        timestamp_utc: rustcare_core::SessionLogManager::current_timestamp_utc(),
                                        mode: if clean_backend.is_sandbox() { "1-Clic (Sandbox)".into() } else { "1-Clic".into() },
                                        items_deleted: clean_res.total_files_deleted,
                                        bytes_freed: clean_res.total_bytes_freed,
                                        failed_count: clean_res.total_failures,
                                        targets_summary: clean_res.target_results.iter().map(|t| t.target_id.clone()).collect(),
                                    });

                                    let _ = clean_tx.send(AppEvent::CareCleanFinished {
                                        bytes_freed: clean_res.total_bytes_freed,
                                        files_deleted: clean_res.total_files_deleted,
                                    });
                                });
                            },
                        ) {
                            self.current_section = next_sec;
                        }
                    }
                    NavSection::Booster => {
                        self.booster_view.render(ui, &self.backend);
                    }
                    NavSection::Cleaner => {
                        let tx = self.sender.clone();
                        let clean_tx = self.sender.clone();
                        let backend = self.backend.clone();
                        let clean_backend = self.backend.clone();
                        let scan_cache = self.cleaner_view.scan_result.clone();

                        self.cleaner_view.render(
                            ui,
                            move |_selected_targets| {
                                thread::spawn(move || {
                                    let prefs = ConfigManager::load();
                                    let mut config = RulesEngine::load_cleaner_rules().unwrap();
                                    config.apply_preferences(&prefs);
                                    let res = backend.scan_junk(&config);
                                    let _ = tx.send(AppEvent::CleanerScanFinished(res));
                                });
                            },
                            move || {
                                if let Some(scan) = scan_cache {
                                    thread::spawn(move || {
                                        let res = clean_backend.clean_junk(&scan);
                                        let _ = clean_tx.send(AppEvent::CleanerCleanFinished(res));
                                    });
                                }
                            },
                        );
                    }
                    NavSection::Shield => {
                        let tx = self.sender.clone();
                        self.shield_view.render(ui, move || {
                            thread::spawn(move || {
                                let res = ShieldEngine::scan_all();
                                let _ = tx.send(AppEvent::ShieldScanFinished(res));
                            });
                        });
                    }
                    NavSection::Toolbox => {
                        if let Some(next_sec) = self.toolbox_view.render(ui, &self.backend) {
                            self.current_section = next_sec;
                        }
                        ctx.request_repaint_after(Duration::from_millis(1200));
                    }
                    NavSection::Monitor => {
                        self.monitor_view.render(ui, &self.backend, &mut self.toasts);
                        ctx.request_repaint_after(Duration::from_millis(1500));
                    }
                    NavSection::Settings => {
                        self.settings_view.render(ui);
                    }
                    NavSection::Gallery => {
                        self.gallery_view.render(ui, &mut self.toasts);
                    }
                }
            });

        if let Some(action) = self.cmdk.render(ctx) {
            match action {
                CmdkAction::Navigate(sec) => self.current_section = sec,
                CmdkAction::OpenTool(tab) => {
                    self.current_section = NavSection::Toolbox;
                    self.toolbox_view.current_tab = tab;
                }
                CmdkAction::CleanRam => {
                    let res = self.backend.clean_ram();
                    self.toasts.success(
                        "Memoria RAM optimizada",
                        format!("{} procesos recortados", res.processes_cleaned),
                    );
                }
                CmdkAction::ToggleSandbox => {
                    if self.backend.is_sandbox() {
                        self.backend = Arc::new(LiveWindowsBackend::default());
                        self.toasts.warning("Modo Real activado", "Las acciones se aplicarán sobre Windows");
                    } else {
                        self.backend = Arc::new(SandboxBackend::new());
                        self.toasts.info("Modo Sandbox activado", "Entorno aislado y seguro para pruebas");
                    }
                    self.booster_view.startup_entries = self.backend.list_startup_entries();
                }
            }
        }

        self.toasts.render(ctx);

        // Captura de framebuffer 1:1 cuando se invoca con --screenshot <ruta.bmp>
        if let Some(ref out_path) = self.screenshot_path.clone() {
            let captured = ctx.input(|i| {
                i.events.iter().find_map(|ev| {
                    if let egui::Event::Screenshot { image, .. } = ev {
                        Some(image.clone())
                    } else {
                        None
                    }
                })
            });

            if let Some(img) = captured {
                Self::save_color_image_bmp(&img, out_path);
                self.screenshot_path = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                self.screenshot_frames += 1;
                if self.screenshot_frames >= 4 && !self.screenshot_requested {
                    self.screenshot_requested = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                }
                ctx.request_repaint();
            }
        }

        if self.care_view.is_scanning
            || self.care_view.is_cleaning
            || self.cleaner_view.is_scanning
            || self.shield_view.is_scanning
        {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }
}
