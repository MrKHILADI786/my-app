mod anthropic;
mod config;

use chrono::Utc;
use config::Settings;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::Mutex;

/// Tracks whether we've already fired a budget alert today, so we don't spam
/// a notification every poll once the threshold is crossed.
#[derive(Default)]
struct AlertState {
    alerted_for_date: Option<chrono::NaiveDate>,
}

type SharedAlertState = Mutex<AlertState>;

#[tauri::command]
fn get_settings(app: AppHandle) -> Settings {
    config::load(&app)
}

#[tauri::command]
fn save_settings(app: AppHandle, settings: Settings) -> Result<(), String> {
    config::save(&app, &settings)?;
    refresh_now(app);
    Ok(())
}

#[tauri::command]
fn refresh_now(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        poll_once(&app).await;
    });
}

async fn poll_once(app: &AppHandle) {
    let settings = config::load(app);
    let Some(key) = settings.admin_api_key.clone().filter(|k| !k.trim().is_empty()) else {
        set_tray_text(app, "Tokens Left — set API key".to_string(), "Right-click > Settings to add your Anthropic Admin API key".to_string());
        return;
    };

    let now = Utc::now();
    let day_start = now
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_utc();

    let usage = anthropic::fetch_usage(&key, day_start, now).await;
    let cost = anthropic::fetch_cost(&key, day_start, now).await;

    match (usage, cost) {
        (Ok(usage), Ok(cost)) => {
            let total_usd = cost.total_usd();
            let total_tokens = usage.total_tokens();
            let title = format!("${:.2} today", total_usd);
            let tooltip = format!(
                "Today so far:\n${:.2} ({} tokens)\nIn: {} · Out: {} · Cache write: {} · Cache read: {}",
                total_usd,
                total_tokens,
                usage.input_tokens,
                usage.output_tokens,
                usage.cache_creation_tokens,
                usage.cache_read_tokens
            );
            set_tray_text(app, title, tooltip);
            maybe_alert_budget(app, total_usd, settings.budget_usd).await;
        }
        (Err(e), _) | (_, Err(e)) => {
            set_tray_text(app, "Tokens Left — error".to_string(), format!("Last fetch failed: {e}"));
        }
    }
}

async fn maybe_alert_budget(app: &AppHandle, spent_today: f64, budget: Option<f64>) {
    let Some(budget) = budget else { return };
    if spent_today < budget {
        return;
    }

    let state: State<SharedAlertState> = app.state();
    let today = Utc::now().date_naive();
    let mut guard = state.lock().await;
    if guard.alerted_for_date == Some(today) {
        return; // already alerted today
    }
    guard.alerted_for_date = Some(today);
    drop(guard);

    let _ = app
        .notification()
        .builder()
        .title("Tokens Left — budget reached")
        .body(format!(
            "Today's Anthropic API spend (${spent_today:.2}) has hit your ${budget:.2} alert threshold."
        ))
        .show();
}

fn set_tray_text(app: &AppHandle, title: String, tooltip: String) {
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_title(Some(&title));
        let _ = tray.set_tooltip(Some(&tooltip));
    }
}

fn start_polling_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            poll_once(&app).await;
            let secs = config::load(&app).refresh_secs.max(30);
            tokio::time::sleep(std::time::Duration::from_secs(secs)).await;
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(SharedAlertState::default())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .invoke_handler(tauri::generate_handler![get_settings, save_settings, refresh_now])
        .setup(|app| {
            let handle = app.handle().clone();

            let open_settings = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
            let refresh = MenuItem::with_id(app, "refresh", "Refresh now", true, None::<&str>)?;
            let quit = PredefinedMenuItem::quit(app, Some("Quit"))?;
            let menu = Menu::with_items(app, &[&refresh, &open_settings, &quit])?;

            let _tray = TrayIconBuilder::with_id("main")
                .menu(&menu)
                .title("Tokens Left")
                .tooltip("Loading Anthropic usage…")
                .on_menu_event(move |app, event| match event.id().as_ref() {
                    "settings" => {
                        if let Some(win) = app.get_webview_window("settings") {
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                    "refresh" => refresh_now(app.clone()),
                    _ => {}
                })
                .build(app)?;

            // Keep the settings window hidden until the user asks for it
            // from the tray menu, instead of a normal app window on launch.
            if let Some(win) = app.get_webview_window("settings") {
                let _ = win.hide();
            }

            start_polling_loop(handle);

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
