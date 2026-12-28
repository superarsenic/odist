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
    embed_resource::compile(RESOURCES, embed_resource::NONE).manifest_optional()?;
    let licences = match env::var_os(LICENCES).map(PathBuf::from) {
        Some(file) => {
            println!("cargo::rerun-if-changed={}", file.display());
            fs::read_to_string(&file)
                .map_err(|error| format!("{LICENCES}, {}: {error}", file.display()))?
        }
        None => NONE.to_owned(),
    };
    let folder = env::var_os("OUT_DIR").ok_or("cargo gave no OUT_DIR")?;
    fs::write(PathBuf::from(folder).join("licences.json"), licences)?;
    Ok(())
}
