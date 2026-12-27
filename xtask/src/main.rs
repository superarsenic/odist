#![forbid(unsafe_code)]

mod bundle;
mod crates;
mod fonts;
mod licences;
mod package;
mod problem;
mod program;
mod rust_library;
mod tools;

use problem::Problem;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str =
    "Use: cargo xtask package [--out FOLDER]\n     cargo xtask licences [--out FOLDER]";

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    match run(&words) {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

fn run(words: &[String]) -> Result<(), Problem> {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let (command, out) = match words[..] {
        [command] => (command, None),
        [command, "--out", folder] => (command, Some(PathBuf::from(folder))),
        _ => return Err(Problem::Usage(USAGE)),
    };
    match command {
        "package" => package::package(out),
        "licences" => package::write_licences(out),
        _ => Err(Problem::Usage(USAGE)),
    }
}
