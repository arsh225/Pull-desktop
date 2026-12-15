mod instagram;
mod links;
mod net;
mod settings;
mod tools;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(tools::Active::default())
        .setup(|app| {
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            settings::get_settings,
            settings::save_settings,
            settings::pick_directory,
            settings::pick_file,
            tools::tool_status,
            tools::install_ytdlp,
            tools::probe,
            tools::start_download,
            tools::cancel_download,
            tools::library,
            tools::reveal,
            tools::open_path
        ])
        .run(tauri::generate_context!())
        .expect("error while building tauri application");
}
