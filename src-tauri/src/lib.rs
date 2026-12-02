mod backup;
mod commands;
mod dashboard;
mod data;
mod db;
mod folders;
mod reports;
mod sms;
mod whatsapp;

use std::fs;

use backup::BackupService;
use db::Database;
use sms::SmsService;
use whatsapp::WhatsAppService;
use tauri::{Manager, WindowEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            fs::create_dir_all(&data_dir)?;
            let database = Database::open(&data_dir.join("vehicle-inspection.db"))?;
            app.manage(database);
            app.manage(BackupService::new(&data_dir));
            app.manage(SmsService::new(&data_dir));
            app.manage(WhatsAppService::default());
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the WhatsApp window stops a running batch; only the main window ends the app.
            if window.label() != "main" {
                if let WindowEvent::Destroyed = event {
                    sms::stop_sending(window.app_handle());
                }
                return;
            }
            if let WindowEvent::Destroyed = event {
                window.app_handle().exit(0);
                return;
            }
            let WindowEvent::CloseRequested { api, .. } = event else { return };
            // Sending stops first, so the backup taken on close includes what was sent.
            sms::stop_sending(window.app_handle());
            if !window.state::<BackupService>().begin_closing() {
                return;
            }
            api.prevent_close();
            let app = window.app_handle().clone();
            tauri::async_runtime::spawn(async move {
                backup::run_on_close(&app).await;
                app.exit(0);
            });
        })
        .invoke_handler(tauri::generate_handler![
            commands::database_info,
            commands::list_clients,
            commands::list_cars,
            commands::client_options,
            commands::car_options,
            commands::save_client,
            commands::save_car,
            commands::preview_delete_client,
            commands::preview_delete_car,
            commands::car_history,
            commands::car_folder_root,
            commands::car_folder_choose,
            commands::car_folder_clear,
            commands::open_car_folder,
            commands::delete_client,
            commands::delete_car,
            commands::report,
            commands::dashboard_series,
            commands::dashboard_summary,
            commands::dashboard_manufacturers,
            commands::sms_reminder_days,
            commands::sms_set_reminder_days,
            commands::sms_interval_seconds,
            commands::sms_pending,
            commands::sms_custom_messages,
            commands::sms_delete_failed,
            commands::sms_delete_failed_listed,
            commands::sms_send_one,
            commands::sms_save_custom_message,
            commands::sms_delete_custom_message,
            commands::sms_save_custom_image,
            commands::sms_remove_custom_image,
            commands::whatsapp_status,
            commands::whatsapp_open,
            commands::whatsapp_log_out,
            commands::sms_send,
            commands::sms_stop,
            commands::sms_progress,
            commands::sms_history,
            commands::sms_templates,
            commands::sms_save_template,
            commands::sms_gateway_settings,
            commands::sms_save_gateway_settings,
            commands::sms_test_gateway,
            commands::export_report,
            commands::backup_status,
            commands::backup_connect,
            commands::backup_cancel_connect,
            commands::backup_disconnect,
            commands::backup_set_passphrase,
            commands::backup_set_retention,
            commands::backup_now,
            commands::backup_list,
            commands::backup_restore,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
