#![forbid(unsafe_code)]

mod color;
mod geometry;
mod kitty;
mod media;
mod options;
mod present;
mod scale;
mod symbols;
mod terminal;

use options::Command;
use std::io::{self, Write};
use std::process::ExitCode;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn run() -> Result<ExitCode> {
    match options::parse(lexopt::Parser::from_env())? {
        Command::Help => writeln!(io::stdout(), "{}", options::HELP)?,
        Command::Version => writeln!(io::stdout(), "silkcell {}", env!("CARGO_PKG_VERSION"))?,
        Command::Render(opts) => return present::run(opts),
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    match run() {
        Ok(status) => status,
        Err(err) => {
            if err
                .downcast_ref::<io::Error>()
                .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe)
            {
                return ExitCode::SUCCESS;
            }
            let _ = writeln!(io::stderr(), "silkcell: {}", err.to_string().escape_debug());
            ExitCode::FAILURE
        }
    }
}
