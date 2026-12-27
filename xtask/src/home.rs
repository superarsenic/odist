use std::env;
use std::path::Path;
use std::process::Command;

const NEUTRAL_NAME: &str = "home";
const OPTIONS_OF_THE_C_COMPILER: &str = "CL";
const SEPARATORS: [&str; 2] = ["\\", "/"];

pub fn leave_out_home(building: &mut Command) {
    let Some(home) = env::home_dir() else {
        return;
    };
    building.args(["--config", &without_home_in_rust(&home)]);
    if cfg!(windows) {
        let others = env::var(OPTIONS_OF_THE_C_COMPILER).unwrap_or_default();
        let options = format!("{others} {}", without_home_in_c(&home));
        building.env(OPTIONS_OF_THE_C_COMPILER, options.trim_start());
    }
}

pub fn names_home(program: &[u8]) -> bool {
    env::home_dir().is_some_and(|home| names_folder(program, &home))
}

fn without_home_in_rust(home: &Path) -> String {
    let home = home.display();
    format!("target.'cfg(all())'.rustflags=['--remap-path-prefix={home}={NEUTRAL_NAME}']")
}

fn without_home_in_c(home: &Path) -> String {
    format!("/d1trimfile:\"{}\"", home.display())
}

fn names_folder(program: &[u8], folder: &Path) -> bool {
    let names = [
        folder.parent().and_then(Path::file_name),
        folder.file_name(),
    ];
    let [Some(above), Some(own)] = names.map(|name| name.map(|name| name.to_string_lossy())) else {
        return false;
    };
    SEPARATORS.iter().any(|separator| {
        let path = format!("{separator}{above}{separator}{own}{separator}").into_bytes();
        let mut places = program.windows(path.len());
        places.any(|place| place[0] == path[0] && place.eq_ignore_ascii_case(&path))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_names_the_folder_is_recognised() {
        let folder = ["disk", "Users", "Somebody"]
            .iter()
            .collect::<std::path::PathBuf>();
        let names = |program: &[u8]| names_folder(program, &folder);
        assert!(names(b"..C:\\Users\\Somebody\\.cargo\\registry"));
        assert!(names(b"/USERS/somebody/.cargo"));
        assert!(!names(b"home\\.cargo\\registry, C:\\Users\\Public\\x"));
        assert!(!names(b"somebody"));
        assert!(!names(b""));
    }

    #[test]
    fn both_compilers_are_told_to_leave_the_folder_out() {
        let folder = Path::new("/users/somebody");
        assert_eq!(
            without_home_in_rust(folder),
            "target.'cfg(all())'.rustflags=['--remap-path-prefix=/users/somebody=home']"
        );
        assert_eq!(without_home_in_c(folder), "/d1trimfile:\"/users/somebody\"");
    }
}
