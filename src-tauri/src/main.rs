#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(cli) = prism_lib::killswitch::parse_cli_args(&args) {
        #[cfg(target_os = "windows")]
        unsafe {
            use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
        let data_dir = cli
            .data_dir
            .unwrap_or_else(prism_lib::storage::resolve_default_data_dir);
        let code = prism_lib::killswitch::handle_cli_disable(&data_dir, cli.elevated_recovery);
        std::process::exit(code);
    }

    prism_lib::run();
}
