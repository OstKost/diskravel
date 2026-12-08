# src/main.rs

// Минимальная точка входа для Tauri приложения
fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![/* Здесь будут обработчики API */])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

// API handlers будут добавлены позже
#[tauri::command]
fn greet(name: String) -> String {
    format!("Hello, {}! The Diskravel GUI Agent is running.", name)
}