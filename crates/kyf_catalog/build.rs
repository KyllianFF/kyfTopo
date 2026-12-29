//! Fabrique la table des équipements à partir de `catalog/`. Un dessin absent ou en trop arrête la compilation.

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::{env, fs};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    key: String,
    name: String,
    category: String,
    color: String,
    extent: [u8; 4],
    #[serde(default)]
    name_below: bool,
}

fn main() -> Result<(), Box<dyn Error>> {
    let catalog = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?).join("../../catalog");
    println!("cargo::rerun-if-changed={}", catalog.display());

    let entries: Vec<Entry> = serde_json::from_slice(&fs::read(catalog.join("devices.json"))?)?;
    let mut drawings = BTreeSet::new();
    for file in fs::read_dir(catalog.join("devices"))? {
        drawings.insert(file?.file_name().to_string_lossy().into_owned());
    }

    let mut table = String::from("static DEVICES: &[DeviceKind] = &[\n");
    for Entry {
        key,
        name,
        category,
        color,
        extent,
        name_below,
    } in &entries
    {
        if key.is_empty() || !key.bytes().all(|c| c.is_ascii_lowercase() || c == b'-') {
            return Err(format!("clé refusée : {key}").into());
        }
        if !drawings.remove(&format!("{key}.svg")) {
            return Err(format!("{key} : dessin absent, ou clé en double").into());
        }
        let rgb = color
            .strip_prefix('#')
            .filter(|hex| hex.len() == 6)
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .ok_or_else(|| format!("{key} : couleur illisible, {color}"))?;
        let [_, red, green, blue] = rgb.to_be_bytes();
        let path = catalog.join("devices").join(format!("{key}.svg"));
        writeln!(
            table,
            "    DeviceKind {{ key: {key:?}, name: {name:?}, category: {category:?}, \
             svg: include_str!({path:?}), color: [{red}, {green}, {blue}], extent: {extent:?}, \
             name_below: {name_below} }},"
        )?;
    }
    table.push_str("];\n");
    if !drawings.is_empty() {
        return Err(format!("dessins absents de devices.json : {drawings:?}").into());
    }
    fs::write(PathBuf::from(env::var("OUT_DIR")?).join("devices.rs"), table)?;
    Ok(())
}
