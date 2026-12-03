//! Punto de Entrada de RustCare GUI
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
pub mod cmdk;
pub mod icons;
pub mod theme;
pub mod toast;
mod views;
pub mod widgets;

use app::RustCareApp;
use eframe::egui;
use theme::RustCareTheme;

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt::init();

    let args: Vec<String> = std::env::args().collect();
    let force_live = args.iter().any(|a| a == "--live");
    let force_sandbox = args.iter().any(|a| a == "--sandbox");

    // En desarrollo (debug) o con flag --sandbox se usa Sandbox por defecto para seguridad total
    let is_sandbox = if force_live {
        false
    } else if force_sandbox {
        true
    } else {
        cfg!(debug_assertions)
    };

    // Modo CLI silencioso para Programador de Tareas / automatización (estilo FluentCleaner)
    if args.iter().any(|a| a == "--scan-json" || a == "--clean-silent") {
        let backend: std::sync::Arc<dyn rustcare_core::SystemBackend> = if is_sandbox {
            std::sync::Arc::new(rustcare_core::SandboxBackend::new())
        } else {
            std::sync::Arc::new(rustcare_core::LiveWindowsBackend::default())
        };
        let prefs = rustcare_core::ConfigManager::load();
        let mut config = rustcare_core::RulesEngine::load_cleaner_rules_with_winapp2(None)
            .unwrap_or_else(|_| rustcare_core::RulesEngine::load_cleaner_rules().expect("cleaner_rules.toml válido"));
        config.apply_preferences(&prefs);

        let scan = backend.scan_junk(&config);
        if args.iter().any(|a| a == "--scan-json") {
            println!("{}", rustcare_core::SessionLogManager::scan_result_to_json(&scan));
            std::process::exit(0);
        }

        // --clean-silent: limpia objetivos seguros habilitados y registra sesión
        for group in &mut config.groups {
            group.targets.retain(|t| t.safety_level == "safe");
        }
        let safe_scan = backend.scan_junk(&config);
        let clean = backend.clean_junk(&safe_scan);
        let summary_names: Vec<String> = safe_scan
            .targets
            .iter()
            .filter(|t| t.file_count > 0)
            .map(|t| t.target_name.clone())
            .collect();
        let _ = rustcare_core::SessionLogManager::record_session(rustcare_core::CleanSessionRecord {
            timestamp_utc: rustcare_core::SessionLogManager::current_timestamp_utc(),
            mode: if is_sandbox { "CLI Silencioso (Sandbox)".into() } else { "CLI Silencioso".into() },
            items_deleted: clean.total_files_deleted,
            bytes_freed: clean.total_bytes_freed,
            failed_count: clean.total_failures,
            targets_summary: summary_names,
        });
        println!(
            "RustCare CLI Silencioso: {} archivos eliminados, {} recuperados, {} fallos.",
            clean.total_files_deleted,
            rustcare_core::CleanerEngine::format_bytes(clean.total_bytes_freed),
            clean.total_failures
        );
        std::process::exit(if clean.total_failures == 0 { 0 } else { 1 });
    }

    let initial_section = if args.iter().any(|a| a == "--gallery") {
        app::NavSection::Gallery
    } else {
        args.iter().position(|a| a == "--view").and_then(|idx| args.get(idx + 1)).map(|s| match s.as_str() {
            "care" => app::NavSection::Care,
            "cleaner" => app::NavSection::Cleaner,
            "booster" => app::NavSection::Booster,
            "shield" => app::NavSection::Shield,
            "toolbox" => app::NavSection::Toolbox,
            "monitor" => app::NavSection::Monitor,
            "settings" => app::NavSection::Settings,
            "gallery" => app::NavSection::Gallery,
            _ => app::NavSection::Care,
        }).unwrap_or(app::NavSection::Care)
    };

    let screenshot_path = args
        .iter()
        .position(|a| a == "--screenshot" || a == "--dump-screenshot")
        .and_then(|idx| args.get(idx + 1))
        .cloned();

    let start_minimized = args.iter().any(|a| a == "--minimized");
    let init_size = if start_minimized {
        [400.0, 270.0]
    } else {
        [1150.0, 720.0]
    };

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(init_size)
            .with_min_inner_size([380.0, 250.0])
            .with_decorations(false)
            .with_title("RustCare - Windows 10/11 Optimization Suite"),
        vsync: true,
        ..Default::default()
    };

    eframe::run_native(
        "RustCare",
        native_options,
        Box::new(move |cc| {
            RustCareTheme::apply(&cc.egui_ctx);
            let mut app = RustCareApp::new(cc, is_sandbox);
            app.current_section = initial_section;
            app.screenshot_path = screenshot_path;
            app.mini_mode = start_minimized;
            Ok(Box::new(app))
        }),
    )
}
