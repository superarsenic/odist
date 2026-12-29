use std::error::Error;
use std::path::PathBuf;
use std::{env, fs};

const RESOURCES: &str = "assets/odist.rc";
const ICON: &str = "assets/brand/odist.ico";
const LICENCES: &str = "ODIST_LICENCES";
const NONE: &str = r#"{"parts":[],"texts":[]}"#;

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed={LICENCES}");
    println!("cargo::rerun-if-changed={ICON}");
    println!("cargo::rerun-if-changed={RESOURCES}");
    let folder = PathBuf::from(env::var_os("OUT_DIR").ok_or("cargo gave no OUT_DIR")?);
    let resources = folder.join("odist.rc");
    fs::write(&resources, resources_of_this_version()?)?;
    embed_resource::compile(&resources, embed_resource::NONE).manifest_optional()?;
    let licences = match env::var_os(LICENCES).map(PathBuf::from) {
        Some(file) => {
            println!("cargo::rerun-if-changed={}", file.display());
            fs::read_to_string(&file)
                .map_err(|error| format!("{LICENCES}, {}: {error}", file.display()))?
        }
        None => NONE.to_owned(),
    };
    fs::write(folder.join("licences.json"), licences)?;
    Ok(())
}

fn resources_of_this_version() -> Result<String, Box<dyn Error>> {
    let numbers = ["MAJOR", "MINOR", "PATCH"]
        .map(|part| env::var(format!("CARGO_PKG_VERSION_{part}")))
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?;
    let icon = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?).join(ICON);
    let icon = icon.to_str().ok_or("the path of the icon is no text")?;
    Ok(fs::read_to_string(RESOURCES)?
        .replace("{icon}", &icon.replace('\\', "/"))
        .replace("{numbers}", &format!("{},0", numbers.join(",")))
        .replace("{version}", &env::var("CARGO_PKG_VERSION")?))
}
