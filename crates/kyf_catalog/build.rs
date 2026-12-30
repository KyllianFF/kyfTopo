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
    short: String,
    prefix: String,
    /// Autres noms sous lesquels il se cherche.
    #[serde(default)]
    aliases: String,
    category: String,
    /// Son rang parmi les plus courants.
    common: Option<u8>,
    color: String,
    extent: [u8; 4],
    #[serde(default)]
    name_below: bool,
    #[serde(default)]
    shared: bool,
    ports: Vec<Ports>,
}

/// Des ports qui se suivent.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Ports {
    /// `{p}` y devient le numéro.
    name: String,
    #[serde(default = "one")]
    count: u16,
    #[serde(default = "one")]
    first: u16,
    kind: String,
    /// En Mbit/s.
    speed: Option<u32>,
    role: Option<String>,
}

fn one() -> u16 {
    1
}

impl Ports {
    fn write(&self) -> Result<String, String> {
        let Self {
            name,
            count,
            first,
            kind,
            speed,
            role,
        } = self;
        let kind = match kind.as_str() {
            "copper" => "Copper",
            "fiber" => "Fiber",
            "radio" => "Radio",
            "virtual" => "Virtual",
            "console" => "Console",
            "storage" => "Storage",
            "usb" => "Usb",
            "other" => "Other",
            _ => return Err(format!("genre de port inconnu : {kind}")),
        };
        let role = match role.as_deref() {
            None => "None",
            Some("access") => "Some(kyf_model::PortRole::Access)",
            Some("uplink") => "Some(kyf_model::PortRole::Uplink)",
            Some("management") => "Some(kyf_model::PortRole::Management)",
            Some("wan") => "Some(kyf_model::PortRole::Wan)",
            Some("lan") => "Some(kyf_model::PortRole::Lan)",
            Some("storage") => "Some(kyf_model::PortRole::Storage)",
            Some("console") => "Some(kyf_model::PortRole::Console)",
            Some(role) => return Err(format!("rôle de port inconnu : {role}")),
        };
        if *count == 0 || (*count > 1 && !name.contains("{p}")) {
            return Err(format!("{name} : {count} ports du même nom"));
        }
        Ok(format!(
            "Ports {{ name: {name:?}, count: {count}, first: {first}, kind: kyf_model::PortKind::{kind}, \
             speed: {speed:?}, role: {role} }}"
        ))
    }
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
        short,
        prefix,
        aliases,
        category,
        common,
        color,
        extent,
        name_below,
        shared,
        ports,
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
        let ports: Vec<String> = ports.iter().map(Ports::write).collect::<Result<_, _>>()?;
        let ports = ports.join(", ");
        let path = catalog.join("devices").join(format!("{key}.svg"));
        writeln!(
            table,
            "    DeviceKind {{ key: {key:?}, name: {name:?}, short: {short:?}, prefix: {prefix:?}, \
             aliases: {aliases:?}, category: {category:?}, common: {common:?}, \
             svg: include_str!({path:?}), color: [{red}, {green}, {blue}], extent: {extent:?}, \
             name_below: {name_below}, shared: {shared}, ports: &[{ports}] }},"
        )?;
    }
    table.push_str("];\n");
    if !drawings.is_empty() {
        return Err(format!("dessins absents de devices.json : {drawings:?}").into());
    }
    fs::write(PathBuf::from(env::var("OUT_DIR")?).join("devices.rs"), table)?;
    Ok(())
}
