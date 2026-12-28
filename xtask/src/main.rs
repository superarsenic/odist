#![forbid(unsafe_code)]

mod bundle;
mod crates;
mod fonts;
mod home;
mod licences;
mod package;
mod problem;
mod program;
mod release;
mod rust_library;
mod tools;

use problem::Problem;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "Use: cargo xtask package [--out FOLDER]\n     cargo xtask licences [--out FOLDER]\n     cargo xtask release KEY FOLDER LAST_RELEASED_VERSION\n     cargo xtask public-key KEY";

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
    match words[..] {
        ["release", key, folder, last] => {
            return release::describe_release(key.as_ref(), folder.as_ref(), last);
        }
        ["public-key", key] => return release::show_public_key(key.as_ref()),
        _ => {}
    }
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
