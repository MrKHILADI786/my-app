use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tauri_plugin_store::StoreExt;

const STORE_FILE: &str = "settings.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    /// Anthropic Admin API key (sk-ant-admin...). Stored only in the local
    /// app-data store file on disk; never sent anywhere but api.anthropic.com.
    pub admin_api_key: Option<String>,
    /// Daily USD spend at which to fire a desktop notification. `None` disables alerts.
    pub budget_usd: Option<f64>,
    pub refresh_secs: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            admin_api_key: None,
            budget_usd: None,
            refresh_secs: 300, // 5 minutes
        }
    }
}

pub fn load(app: &AppHandle) -> Settings {
    let store = match app.store(STORE_FILE) {
        Ok(s) => s,
        Err(_) => return Settings::default(),
    };
    store
        .get("settings")
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

pub fn save(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let store = app.store(STORE_FILE).map_err(|e| e.to_string())?;
    store.set("settings", serde_json::to_value(settings).map_err(|e| e.to_string())?);
    store.save().map_err(|e| e.to_string())
}
