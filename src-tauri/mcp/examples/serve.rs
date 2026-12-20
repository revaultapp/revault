//! The MCP server without the app around it, for the MCP Inspector in CI:
//! `cargo run -p revault-mcp --example serve -- --allow <folder>`.

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    std::process::exit(revault_mcp::main(&args, env!("CARGO_PKG_VERSION")));
}
