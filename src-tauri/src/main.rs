// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `revault mcp --allow <folder>…`: headless MCP server on stdio. Dispatched before
    // Tauri starts, so no window opens and single-instance never forwards these args.
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|a| a == "mcp") {
        std::process::exit(revault_mcp::main(&args[1..], env!("CARGO_PKG_VERSION")));
    }
    revault_lib::run()
}
