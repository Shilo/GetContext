#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::{WebviewUrl, WebviewWindowBuilder};

#[tauri::command]
fn report_ready() -> Result<(), String> {
    if let Some(path) = std::env::var_os("GETCONTEXT_SPIKE_READY") {
        std::fs::write(path, b"ready").map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let mut window =
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                    .title("Tauri baseline")
                    .inner_size(800.0, 600.0);
            if let Some(path) = std::env::var_os("GETCONTEXT_SPIKE_PROFILE") {
                window = window.data_directory(path.into());
            }
            window.build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![report_ready])
        .run(tauri::generate_context!())
        .expect("run the baseline window");
}
