//! Minimal GVAS writer (Unreal Engine SaveGame) with reading through `uesave`.
//!
//! `uesave` reads any GVAS file, but its public API cannot build a `Save` from
//! scratch (private `PackageVersion` fields and tag schema). Project state is
//! therefore written by this compact writer and read back through `uesave`, so
//! the format stays genuinely UE-compatible.

use std::fs::File;
use std::io::Write;
use std::path::Path;

use uesave::{Property, Save};

pub enum Value<'a> {
    Str(&'a str),
    Int(i32),
    #[allow(dead_code)]
    Bool(bool),
}

const ENGINE_VERSION: (u16, u16, u16) = (5, 3, 0);

pub fn write_file(
    path: &Path,
    save_class: &str,
    props: &[(&str, Value<'_>)],
) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let bytes = encode(save_class, props);
    let mut file = File::create(path)?;
    file.write_all(&bytes)
}

pub fn encode(save_class: &str, props: &[(&str, Value<'_>)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"GVAS");
    out.extend_from_slice(&2u32.to_le_bytes()); // SaveGameFileVersion
    out.extend_from_slice(&522u32.to_le_bytes()); // PackageFileUEVersion
    out.extend_from_slice(&ENGINE_VERSION.0.to_le_bytes());
    out.extend_from_slice(&ENGINE_VERSION.1.to_le_bytes());
    out.extend_from_slice(&ENGINE_VERSION.2.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // Changelist
    write_fstring(&mut out, "+++UE5+Release-5.3");
    out.extend_from_slice(&3u32.to_le_bytes()); // CustomVersionFormat: Optimized
    out.extend_from_slice(&0u32.to_le_bytes()); // CustomVersions count
    write_fstring(&mut out, save_class);

    for (name, value) in props {
        write_property(&mut out, name, value);
    }
    write_fstring(&mut out, "None");
    out
}

fn write_property(out: &mut Vec<u8>, name: &str, value: &Value<'_>) {
    write_fstring(out, name);
    match value {
        Value::Str(text) => {
            let mut data = Vec::new();
            write_fstring(&mut data, text);
            write_fstring(out, "StrProperty");
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes()); // ArrayIndex
            out.push(0); // HasPropertyGuid
            out.extend_from_slice(&data);
        }
        Value::Int(number) => {
            write_fstring(out, "IntProperty");
            out.extend_from_slice(&4u32.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.push(0);
            out.extend_from_slice(&number.to_le_bytes());
        }
        Value::Bool(flag) => {
            write_fstring(out, "BoolProperty");
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.push(*flag as u8);
            out.push(0); // HasPropertyGuid
        }
    }
}

fn write_fstring(out: &mut Vec<u8>, text: &str) {
    if text.is_ascii() {
        out.extend_from_slice(&((text.len() + 1) as i32).to_le_bytes());
        out.extend_from_slice(text.as_bytes());
        out.push(0);
    } else {
        let units: Vec<u16> = text.encode_utf16().collect();
        out.extend_from_slice(&(-((units.len() + 1) as i32)).to_le_bytes());
        for unit in units {
            out.extend_from_slice(&unit.to_le_bytes());
        }
        out.extend_from_slice(&0u16.to_le_bytes());
    }
}

/// Reads all string properties of a GVAS file (through `uesave`).
pub fn read_strings(path: &Path) -> Result<Vec<(String, String)>, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let save = Save::read(&mut file).map_err(|e| e.to_string())?;
    let mut result = Vec::new();
    for (key, value) in &save.root.properties {
        if let Property::Str(text) = value {
            result.push((key.1.clone(), text.clone()));
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gvas_roundtrip_via_uesave() {
        let path = std::env::temp_dir().join("rustreal_gvas_roundtrip.sav");
        write_file(
            &path,
            "RustrealProject",
            &[
                ("ProjectState", Value::Str("{\"actors\":[]}")),
                ("FormatVersion", Value::Int(1)),
                ("Imported", Value::Bool(false)),
            ],
        )
        .unwrap();
        let strings = read_strings(&path).unwrap();
        assert_eq!(strings[0].0, "ProjectState");
        assert_eq!(strings[0].1, "{\"actors\":[]}");
        let _ = std::fs::remove_file(path);
    }
}
