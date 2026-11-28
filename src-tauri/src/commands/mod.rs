use tauri::ipc::Invoke;

pub mod accounts;
mod launch_control;
pub mod logs;
pub mod modpacks;
pub mod settings;
pub mod utils;
pub mod window;

pub fn handler() -> impl Fn(Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        window::open_console_window,
        modpacks::list_modpacks,
        modpacks::start_modpack,
        modpacks::stop_modpack,
        modpacks::cancel_modpack,
        modpacks::open_modpacks_folder,
        modpacks::delete_all_modpacks,
        accounts::display_account,
        accounts::add_account,
        accounts::del_account,
        accounts::list_accounts,
        accounts::switch_active_account,
        accounts::get_active_account,
        accounts::display_active_account,
        accounts::clear_all_accounts,
        settings::display_modpack_settings,
        settings::update_modpack_settings,
        settings::reset_all_settings,
        utils::os_total_memory_info,
        utils::open_launcher_folder,
        utils::clear_cache,
        logs::read_log_file,
    ]
}
