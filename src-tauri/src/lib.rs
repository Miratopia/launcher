mod commands;
mod events;
mod runners;
mod types;
mod utils;

use lighty_launcher::{core::AppState, event::EventBus};
use tauri::Manager;

const EVENT_BUS_SIZE: usize = 1000;
const MAIN_WINDOW_LABEL: &str = "main";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run(_app_state: AppState) -> anyhow::Result<()> {
    let event_bus = EventBus::new(EVENT_BUS_SIZE);
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_opener::init());

    builder = runners::setup(builder);

    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let _ = app
                .get_webview_window(MAIN_WINDOW_LABEL)
                .expect("no main window")
                .set_focus();
        }));
        println!("Single instance plugin OK");
    }

    /* Remove native windows decoration to use a custom title bar */
    let window_state_flags = tauri_plugin_window_state::StateFlags::all()
        & !tauri_plugin_window_state::StateFlags::DECORATIONS;
    // GTK/Wayland ne restaure pas la même taille que celle mesurée avec une
    // fenêtre sans décorations : les marges CSD sont retirées à chaque ouverture.
    // Garder la taille de base évite ce rétrécissement cumulatif sous Linux.
    #[cfg(target_os = "linux")]
    let window_state_flags = window_state_flags & !tauri_plugin_window_state::StateFlags::SIZE;
    builder = builder.plugin(
        tauri_plugin_window_state::Builder::new()
            .with_state_flags(window_state_flags)
            .build(),
    );
    builder = builder.plugin(tauri_plugin_store::Builder::default().build());
    // builder = builder.manage(event_bus.clone());
    builder = builder.invoke_handler(commands::handler());
    builder = builder.manage(event_bus.clone());

    let app = builder
        .build(tauri::generate_context!())
        .unwrap_or_else(|e| {
            println!("Erreur Tauri: {:?}", e);
            panic!("error while building tauri application");
        });
    println!("Tauri build OK");

    if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        const ICON: tauri::image::Image<'_> = tauri::include_image!("icons/32x32.png");
        let _ = window.set_icon(ICON);
    }

    let app_handle = app.handle().clone();
    events::spawn_event_listener(app_handle, event_bus.clone());

    // use std::sync::{Arc, Mutex};
    use tauri::{RunEvent, WindowEvent};

    // // On utilise un Arc<Mutex<bool>> pour suivre si Minecraft est lancé
    // let is_mc_running: Arc<Mutex<bool>> = Arc::new(Mutex::new(false));

    // // Vérifie la présence d'une instance Minecraft au démarrage
    // let instance_id = "minecraft".to_string(); // ou autre id selon logique
    // let instance_present = commands::game::get_instance(instance_id.clone()).unwrap_or(false);
    // println!("Instance présente au démarrage : {}", instance_present);

    app.run(move |_app_handle, event| {
        match &event {
            RunEvent::WindowEvent { label, event, .. } => {
                if label == MAIN_WINDOW_LABEL {
                    if let WindowEvent::CloseRequested { api: _, .. } = event {
                        //     // let running = is_mc_running.lock().unwrap();
                        //     // if *running {
                        //     //     // Si Minecraft est lancé, on cache la fenêtre
                        //     //     if let Some(window) = app_handle.get_webview_window("main") {
                        //     //         let _ = window.hide();
                        //     //     }
                        //     //     api.prevent_close();
                        //     // } else {
                        //     //     // Sinon, on quitte normalement
                        //     //     // rien à faire, la fenêtre se ferme
                        //     // }
                    }
                }
            }
            _ => {}
        }
    });

    Ok(())
}
