use crate::problem::{Problem, at};
use serde_json::Value;
use std::env::consts::EXE_SUFFIX;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const PROGRAM: &str = "odist-app";
const ABOUT_VERSION: &str = "0.9.3";

pub struct Workspace {
    pub root: PathBuf,
    pub target_folder: PathBuf,
    pub triple: &'static str,
    cargo: PathBuf,
}

impl Workspace {
    pub fn find() -> Result<Self, Problem> {
        let triple = if cfg!(all(windows, target_arch = "x86_64")) {
            "x86_64-pc-windows-msvc"
        } else if cfg!(all(windows, target_arch = "aarch64")) {
            "aarch64-pc-windows-msvc"
        } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            "x86_64-unknown-linux-gnu"
        } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            "aarch64-apple-darwin"
        } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
            "x86_64-apple-darwin"
        } else {
            return Err(Problem::System);
        };
        let root = root();
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
        let mut found = Self {
            root,
            target_folder: PathBuf::new(),
            triple,
            cargo: cargo.into(),
        };
        let mut asking = found.cargo();
        asking.args(["metadata", "--no-deps", "--format-version=1", "--locked"]);
        let about: Value = serde_json::from_str(&output(asking)?)
            .map_err(|_| Problem::Output("cargo metadata"))?;
        let folder = about.get("target_directory").and_then(Value::as_str);
        found.target_folder = folder.ok_or(Problem::Output("cargo metadata"))?.into();
        Ok(found)
    }

    pub fn cargo(&self) -> Command {
        let mut command = Command::new(&self.cargo);
        command.current_dir(&self.root);
        command
    }

    pub fn rustc(&self) -> Command {
        let name = format!("rustc{EXE_SUFFIX}");
        Command::new(self.cargo.with_file_name(name))
    }

    pub fn cargo_about(&self) -> Result<Command, Problem> {
        let tools = self.target_folder.join("tools");
        let program = tools.join("bin").join(format!("cargo-about{EXE_SUFFIX}"));
        if !is_wanted_version(&program) {
            let build = tools.join("build");
            let mut installing = self.cargo();
            installing
                .args(["install", "cargo-about", "--locked", "--force"])
                .args(["--features", "cli", "--version"])
                .arg(format!("={ABOUT_VERSION}"))
                .arg("--root")
                .arg(&tools)
                .arg("--target-dir")
                .arg(&build);
            run(installing)?;
            fs::remove_dir_all(&build).map_err(at(&build))?;
        }
        let mut command = Command::new(program);
        command.arg("about").current_dir(&self.root);
        Ok(command)
    }
}

pub fn root() -> PathBuf {
    let own = Path::new(env!("CARGO_MANIFEST_DIR"));
    own.parent().unwrap_or(own).to_owned()
}

fn is_wanted_version(about: &Path) -> bool {
    let mut asking = Command::new(about);
    asking.args(["about", "--version"]);
    let version = output(asking).unwrap_or_default();
    version.split_whitespace().last() == Some(ABOUT_VERSION)
}

fn name_of(command: &Command) -> String {
    let program = Path::new(command.get_program()).file_stem();
    let first = command.get_args().next().unwrap_or_default();
    let program = program.unwrap_or_default().to_string_lossy();
    format!("{program} {}", first.to_string_lossy())
}

pub fn run(mut command: Command) -> Result<(), Problem> {
    let name = name_of(&command);
    let status = command.status().map_err(|error| Problem::Start {
        command: name.clone(),
        error,
    })?;
    status.success().then_some(()).ok_or(Problem::Command(name))
}

fn writing_to(mut command: Command, file: &Path) -> Command {
    command.arg("--output-file").arg(file);
    command
}

pub fn output_through_a_file(command: Command, file: &Path) -> Result<String, Problem> {
    run(writing_to(command, file))?;
    fs::read_to_string(file).map_err(at(file))
}

pub fn output(mut command: Command) -> Result<String, Problem> {
    let name = name_of(&command);
    command.stderr(std::process::Stdio::inherit());
    let output = command.output().map_err(|error| Problem::Start {
        command: name.clone(),
        error,
    })?;
    if !output.status.success() {
        return Err(Problem::Command(name));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_result_goes_into_a_file_because_powershell_must_not_pass_it_on() {
        let command = writing_to(Command::new("cargo-about"), Path::new("found.json"));
        let words: Vec<_> = command.get_args().collect();
        assert_eq!(words, ["--output-file", "found.json"]);
    }
}
