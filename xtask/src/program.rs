use crate::problem::Problem;
use object::elf::DT_NEEDED;
use object::endian::LittleEndian;
use object::macho::MachHeader64;
use object::read::elf::ElfFile64;
use object::read::macho::{MachHeader, MachOFile64};
use object::read::pe::PeFile64;
use object::{File, FileKind};

const WINDOWS_LIBRARIES: [&str; 28] = [
    "advapi32.dll",
    "api-ms-win-core-synch-l1-2-0.dll",
    "api-ms-win-core-winrt-error-l1-1-0.dll",
    "api-ms-win-core-winrt-l1-1-0.dll",
    "api-ms-win-shcore-scaling-l1-1-1.dll",
    "bcryptprimitives.dll",
    "combase.dll",
    "comctl32.dll",
    "crypt32.dll",
    "d3d11.dll",
    "dcomp.dll",
    "dwmapi.dll",
    "dwrite.dll",
    "dxgi.dll",
    "gdi32.dll",
    "gdiplus.dll",
    "icuuc.dll",
    "imm32.dll",
    "kernel32.dll",
    "ntdll.dll",
    "ole32.dll",
    "oleaut32.dll",
    "shell32.dll",
    "uiautomationcore.dll",
    "user32.dll",
    "userenv.dll",
    "winmm.dll",
    "ws2_32.dll",
];
const LINUX_LIBRARIES: [&str; 8] = [
    "ld-linux-x86-64.so.2",
    "libc.so.6",
    "libfontconfig.so.1",
    "libgcc_s.so.1",
    "libm.so.6",
    "libxcb.so.1",
    "libxkbcommon-x11.so.0",
    "libxkbcommon.so.0",
];

const FOLDERS_OF_MACOS: [&str; 2] = ["/usr/lib/", "/system/library/"];

pub fn check_libraries(program: &[u8]) -> Result<Vec<String>, Problem> {
    let libraries = libraries_of(program)?;
    let foreign: Vec<String> = libraries
        .iter()
        .filter(|library| !is_of_the_system(library))
        .cloned()
        .collect();
    if foreign.is_empty() {
        Ok(libraries)
    } else {
        Err(Problem::ForeignLibraries(foreign))
    }
}

fn is_of_the_system(library: &str) -> bool {
    let library = library.to_lowercase();
    WINDOWS_LIBRARIES.contains(&library.as_str())
        || LINUX_LIBRARIES.contains(&library.as_str())
        || FOLDERS_OF_MACOS
            .iter()
            .any(|folder| library.starts_with(folder))
}

fn libraries_of(program: &[u8]) -> Result<Vec<String>, Problem> {
    let mut names: Vec<&[u8]> = Vec::new();
    match FileKind::parse(program)? {
        FileKind::Pe64 => {
            let file = PeFile64::parse(program)?;
            if let Some(table) = file.import_table()? {
                let mut entries = table.descriptors()?;
                while let Some(entry) = entries.next()? {
                    names.push(table.name(entry.name.get(LittleEndian))?);
                }
            }
            if let Some(table) = file.delay_load_import_table()? {
                let mut entries = table.descriptors()?;
                while let Some(entry) = entries.next()? {
                    names.push(table.name(entry.dll_name_rva.get(LittleEndian))?);
                }
            }
        }
        FileKind::Elf64 => {
            let file = ElfFile64::<LittleEndian>::parse(program)?;
            let table = file.elf_dynamic_table()?;
            for entry in table.iter() {
                if entry.tag == DT_NEEDED {
                    names.push(table.string(entry)?);
                }
            }
        }
        FileKind::MachO64 => {
            let file: MachOFile64<LittleEndian> = MachOFile64::parse(program)?;
            let header: &MachHeader64<LittleEndian> = file.macho_header();
            let mut commands = header.load_commands(LittleEndian, program, 0)?;
            while let Some(command) = commands.next()? {
                if let Some(library) = command.dylib()? {
                    names.push(command.string(LittleEndian, library.dylib.name)?);
                }
            }
        }
        _ => {
            File::parse(program)?;
            return Err(Problem::System);
        }
    }
    let names = names.into_iter().map(String::from_utf8_lossy);
    let mut names: Vec<String> = names.map(|name| name.into_owned()).collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup_by_key(|name| name.to_lowercase());
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RENAMED: (&[u8], &[u8]) = if cfg!(windows) {
        (b"ntdll.dll\0", b"other.dll\0")
    } else if cfg!(target_os = "macos") {
        (
            b"/usr/lib/libSystem.B.dylib\0",
            b"/opt/lib/libSystem.B.dylib\0",
        )
    } else {
        (b"libc.so.6\0", b"libo.so.6\0")
    };

    fn this_program() -> Vec<u8> {
        std::fs::read(std::env::current_exe().unwrap()).unwrap()
    }

    #[test]
    fn a_program_that_needs_only_the_system_is_accepted() {
        let libraries = check_libraries(&this_program()).unwrap();
        let common = if cfg!(windows) {
            "kernel32.dll"
        } else if cfg!(target_os = "macos") {
            "/usr/lib/libSystem.B.dylib"
        } else {
            "libc.so.6"
        };
        let mut names = libraries.iter();
        assert!(names.any(|name| name.eq_ignore_ascii_case(common)));
    }

    #[test]
    fn a_library_of_somebody_else_is_refused_by_name() {
        let (known, foreign) = RENAMED;
        let mut program = this_program();
        let last = program.len() - known.len();
        for start in 0..=last {
            if &program[start..start + known.len()] == known {
                program[start..start + known.len()].copy_from_slice(foreign);
            }
        }
        let Err(Problem::ForeignLibraries(names)) = check_libraries(&program) else {
            panic!("a foreign library was accepted");
        };
        let foreign = foreign.strip_suffix(b"\0").unwrap();
        assert_eq!(names, [String::from_utf8_lossy(foreign)]);
    }

    #[test]
    fn what_updates_need_of_windows_is_of_the_system() {
        for library in ["CRYPT32.dll", "WS2_32.dll"] {
            assert!(is_of_the_system(library), "{library}");
        }
    }

    #[test]
    fn libraries_of_compilers_are_foreign() {
        for library in [
            "VCRUNTIME140.dll",
            "ucrtbase.dll",
            "libstdc++.so.6",
            "/opt/homebrew/lib/libpng.dylib",
            "@rpath/libother.dylib",
        ] {
            assert!(!is_of_the_system(library), "{library}");
        }
    }

    #[test]
    fn what_is_no_program_is_refused() {
        assert!(matches!(check_libraries(b"text"), Err(Problem::Program(_))));
    }
}
