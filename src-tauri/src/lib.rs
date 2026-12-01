use std::sync::Mutex;

use igc_core::store::{Root, Store};
use tauri::{Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
async fn get_roots(store: State<'_, Mutex<Store>>) -> Result<Vec<Root>, String> {
    store
        .lock()
        .map_err(|_| "App state is unavailable".to_owned())?
        .roots()
        .map_err(|error| format!("Cannot load root folders: {error}"))
}

#[tauri::command]
async fn choose_folder(window: WebviewWindow) -> Result<Option<String>, String> {
    let dialog = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Choose a folder to scan");
    let selection = tauri::async_runtime::spawn_blocking(move || dialog.blocking_pick_folder())
        .await
        .map_err(|error| format!("Cannot open the folder picker: {error}"))?;

    selection
        .map(|folder| {
            folder
                .into_path()
                .map_err(|error| format!("Cannot use the selected folder: {error}"))?
                .into_os_string()
                .into_string()
                .map_err(|_| "The selected folder path is not valid Unicode".to_owned())
        })
        .transpose()
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let app_data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&app_data_dir)?;
            let store = Store::open(&app_data_dir.join("state.db"))?;
            app.manage(Mutex::new(store));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![get_roots, choose_folder])
        .run(tauri::generate_context!())
        .expect("run Intuitive Git Client");
}
