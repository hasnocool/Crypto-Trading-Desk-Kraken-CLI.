#![forbid(unsafe_code)]

//! Minimal operator CLI for the foundation milestone.
//! No exchange or model calls are performed by these commands.

use std::process::ExitCode;
use trading_domain::ExecutionMode;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);

    match args.next().as_deref() {
        Some("version") => {
            println!("desk {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("mode") => {
            println!("mode: {:?}", ExecutionMode::Research);
            println!("live trading: unavailable in this build");
            ExitCode::SUCCESS
        }
        Some("doctor") => {
            println!("Kraken AI Trading Desk foundation");
            println!("runtime mode: research");
            println!("exchange credentials: not required");
            println!("exchange adapter: not implemented");
            println!("agent orchestration: disabled");
            println!("order execution: not implemented");
            ExitCode::SUCCESS
        }
        Some("help") | None => {
            print_help();
            ExitCode::SUCCESS
        }
        Some(command) => {
            eprintln!("unknown command: {command}");
            print_help();
            ExitCode::from(2)
        }
    }
}

fn print_help() {
    println!("desk — Kraken AI Trading Desk");
    println!();
    println!("Usage:");
    println!("  desk help      Show this help");
    println!("  desk version   Show application version");
    println!("  desk mode      Show the hard-coded safe startup mode");
    println!("  desk doctor    Report foundation capabilities");
}
