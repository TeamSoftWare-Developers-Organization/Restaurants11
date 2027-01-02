pub mod grpc_client;
pub mod license;
pub mod printer;
pub mod storage;
pub mod zkteco;

use obfstr::obfstr;
use std::path::PathBuf;
use tauri::Manager;

#[cfg(windows)]
use obfstr::wide;
#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
#[cfg(windows)]
use windows::Win32::System::Threading::CreateMutexW;

mod commands {
    use obfstr::obfstr;
    use serde::Serialize;

    #[derive(Debug, Clone, Serialize, PartialEq, Eq)]
    pub struct CoreStatus {
        pub engine: String,
        pub version: String,
        pub python_sidecar_removed: bool,
    }

    #[tauri::command]
    pub fn get_core_status() -> CoreStatus {
        CoreStatus {
            engine: obfstr!("rust-native-tauri-v2").to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            python_sidecar_removed: true,
        }
    }

    #[tauri::command]
    pub fn get_hardware_fingerprint() -> String {
        crate::license::compute_hardware_fingerprint()
    }

    #[tauri::command]
    pub fn verify_license_blob(
        envelope: crate::license::SignedLicenseEnvelope,
        openbao_pubkey_hex: String,
        last_seen_utc: i64,
    ) -> (crate::license::LicenseStatus, i64) {
        let mut updated_last_seen = last_seen_utc;
        let hwid = crate::license::compute_hardware_fingerprint();
        let now = crate::license::current_utc_secs();
        let status = crate::license::verify_license(
            &envelope,
            &openbao_pubkey_hex,
            &hwid,
            &mut updated_last_seen,
            now,
        );
        (status, updated_last_seen)
    }
    #[tauri::command]
    pub fn print_receipt_80mm(
        printer_ip: String,
        header_text: String,
        seller_name: String,
        vat_number: String,
        timestamp_iso: String,
        total_with_vat: String,
        vat_amount: String,
        signed_driver_qr: String,
        open_cash_drawer: bool,
    ) -> Result<(), String> {
        let tlv = crate::printer::build_zatca_tlv_base64(
            &seller_name,
            &vat_number,
            &timestamp_iso,
            &total_with_vat,
            &vat_amount,
        );
        let escpos = crate::printer::build_receipt_escpos_80mm(
            &header_text,
            &tlv,
            &signed_driver_qr,
            open_cash_drawer,
        );
        crate::printer::send_escpos_tcp(&printer_ip, 9100, &escpos)
    }

    #[tauri::command]
    pub fn check_zkteco_connection(device_ip: String) -> Result<bool, String> {
        crate::zkteco::ping_zkteco_device(&device_ip, 4370)
    }
}

pub use commands::{
    check_zkteco_connection, get_core_status, get_hardware_fingerprint, print_receipt_80mm,
    verify_license_blob, CoreStatus,
};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(windows)]
    let _instance_mutex = unsafe {
        let mutex_name = wide!("Global\\RestoERP_POS_SingleInstance_Mutex");
        let handle = CreateMutexW(None, true, PCWSTR(mutex_name.as_ptr()));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            eprintln!("[SingleInstance] Another instance is already running.");
            return;
        }
        handle.ok()
    };

    let app = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::get_core_status,
            commands::get_hardware_fingerprint,
            commands::verify_license_blob,
            commands::print_receipt_80mm,
            commands::check_zkteco_connection
        ])
        .setup(|app| {
            let handle = app.handle().clone();

            std::thread::spawn(move || {
                let main_url = tauri::WebviewUrl::App(PathBuf::new());
                if let Ok(main_window) = tauri::WebviewWindowBuilder::new(&handle, "main", main_url)
                    .title(obfstr!("RestoSystem - نظام إدارة المطاعم ونقاط البيع"))
                    .inner_size(1366.0, 768.0)
                    .min_inner_size(1024.0, 700.0)
                    .center()
                    .resizable(true)
                    .maximized(true)
                    .theme(Some(tauri::Theme::Dark))
                    .build()
                {
                    let _ = main_window.set_focus();
                }

                if let Some(splash) = handle.get_webview_window("splash") {
                    let _ = splash.close();
                }
            });

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("خطأ أثناء تهيئة نواة Rust في تطبيق Tauri");

    app.run(|_app_handle, _event| {});
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_status_reports_pure_rust_without_python() {
        let status = get_core_status();
        assert_eq!(status.engine, "rust-native-tauri-v2");
        assert!(status.python_sidecar_removed);
    }
}
