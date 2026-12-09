#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `stash.exe mcp` is the MCP server for AI clients: no window, no single-instance lock
    if std::env::args().nth(1).as_deref() == Some("mcp") {
        std::process::exit(stash_lib::run_mcp());
    }
    stash_lib::run()
}
