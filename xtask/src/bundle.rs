use crate::problem::{Problem, at};
use crate::tools::run;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const OLDEST_MACOS: &str = "12.0";
pub const DEPLOYMENT_VARIABLE: &str = "MACOSX_DEPLOYMENT_TARGET";
const BUNDLE: &str = "Odist.app";
const IDENTIFIER: &str = "app.odist";
const ICON: &str = "odist.icns";
const EXECUTABLE: &str = "odist";
const SIGNED_BY_NOBODY: &str = "-";

pub fn bundle(
    program: &Path,
    licences: &Path,
    icon: &Path,
    out: &Path,
) -> Result<PathBuf, Problem> {
    let bundle = out.join(BUNDLE);
    if bundle.exists() {
        fs::remove_dir_all(&bundle).map_err(at(&bundle))?;
    }
    let contents = bundle.join("Contents");
    let (programs, resources) = (contents.join("MacOS"), contents.join("Resources"));
    for folder in [&programs, &resources] {
        fs::create_dir_all(folder).map_err(at(folder))?;
    }
    let about = contents.join("Info.plist");
    fs::write(&about, about_bundle(env!("CARGO_PKG_VERSION"))).map_err(at(&about))?;
    for (from, to) in [
        (program, programs.join(EXECUTABLE)),
        (licences, resources.join("licences.txt")),
        (icon, resources.join(ICON)),
    ] {
        fs::copy(from, &to).map_err(at(&to))?;
    }
    Ok(bundle)
}

pub fn sign(bundle: &Path) -> Result<(), Problem> {
    let mut signing = Command::new("codesign");
    signing
        .args(["--force", "--sign", SIGNED_BY_NOBODY])
        .arg(bundle);
    run(signing)
}

fn about_bundle(version: &str) -> String {
    let texts = [
        ("CFBundleName", "Odist"),
        ("CFBundleDisplayName", "Odist"),
        ("CFBundleIdentifier", IDENTIFIER),
        ("CFBundleExecutable", EXECUTABLE),
        ("CFBundleIconFile", ICON),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleInfoDictionaryVersion", "6.0"),
        ("CFBundleShortVersionString", version),
        ("CFBundleVersion", version),
        ("LSMinimumSystemVersion", OLDEST_MACOS),
        (
            "LSApplicationCategoryType",
            "public.app-category.productivity",
        ),
    ];
    let texts = texts.map(|(key, text)| format!("  <key>{key}</key><string>{text}</string>\n"));
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n{}  \
         <key>NSHighResolutionCapable</key><true/>\n</dict>\n</plist>\n",
        texts.concat()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bundle_holds_the_program_its_description_and_the_licences() {
        let place = std::env::temp_dir().join(format!("odist-bundle-{}", std::process::id()));
        fs::create_dir_all(&place).unwrap();
        let (program, licences) = (place.join("built"), place.join("texts"));
        fs::write(&program, "program").unwrap();
        fs::write(&licences, "licences").unwrap();
        let icon = place.join("picture");
        fs::write(&icon, "icon").unwrap();
        for _ in 0..2 {
            let bundle = bundle(&program, &licences, &icon, &place).unwrap();
            let text = |file: &str| fs::read_to_string(bundle.join("Contents").join(file)).unwrap();
            assert_eq!(text("MacOS/odist"), "program");
            assert_eq!(text("Resources/licences.txt"), "licences");
            assert_eq!(text("Resources/odist.icns"), "icon");
            let about = text("Info.plist");
            assert!(about.contains("<key>CFBundleExecutable</key><string>odist</string>"));
            assert_eq!(
                about.matches("<key>").count(),
                about.matches("</key>").count()
            );
        }
        fs::remove_dir_all(place).unwrap();
    }
}
