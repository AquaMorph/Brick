//! Generate the website's camera checker from Canon's English API reference.

use crate::edsdk;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use zip::ZipArchive;

pub fn run(path: Option<&str>) -> Result<(), String> {
    let root = edsdk::workspace_root();
    let archives = match path {
        Some(path) => vec![path.into()],
        None => edsdk::find_archives(&root)?,
    };
    let (first, others) = archives
        .split_first()
        .ok_or("no EDSDK*.zip found, pass a Canon download to cargo xtask cameras")?;
    let pdf = reference(first)?;
    for path in others {
        if reference(path)? != pdf {
            return Err("EDSDK references differ, select one with cargo xtask cameras ZIP".into());
        }
    }

    let mut child = Command::new("pdftotext")
        .args(["-layout", "-enc", "UTF-8", "-", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run pdftotext (install Poppler): {e}"))?;
    // Drain stdout while writing the PDF so neither pipe can fill up.
    let mut stdin = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || stdin.write_all(&pdf));
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    writer.join().unwrap().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!("pdftotext failed: {}", output.status));
    }
    let text = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
    let data = generate(&text)?;
    let dest = root.join("website/data/cameras.json");
    fs::write(&dest, data).map_err(|e| format!("{}: {e}", dest.display()))?;
    println!("Generated {} from {}", dest.display(), first.display());
    Ok(())
}

fn reference(path: &Path) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut zip = ZipArchive::new(file).map_err(|e| format!("{}: {e}", path.display()))?;
    let index = zip
        .file_names()
        .position(|name| name.is_ok_and(|name| name.rsplit('/').next() == Some("EDSDK_API_EN.pdf")))
        .ok_or_else(|| format!("{}: missing EDSDK_API_EN.pdf", path.display()))?;
    let mut pdf = Vec::new();
    zip.by_index(index)
        .map_err(|e| e.to_string())?
        .read_to_end(&mut pdf)
        .map_err(|e| e.to_string())?;
    Ok(pdf)
}

fn generate(text: &str) -> Result<String, String> {
    let mut lines = text.lines().map(str::trim);
    let version = lines
        .find_map(|line| line.strip_prefix("EDSDK ")?.strip_suffix(" API"))
        .ok_or("missing EDSDK version")?;
    lines
        .find(|line| *line == "1.3 Supported Cameras")
        .ok_or("missing section 1.3")?;
    let date = lines
        .find(|line| !line.is_empty())
        .and_then(|line| {
            line.strip_prefix("The following models are supported as of ")?
                .strip_suffix('.')
        })
        .ok_or("missing camera support date")?;

    let mut models = BTreeMap::new();
    let mut complete = false;
    for line in lines {
        if line == "*1 Remote capture functions are not supported." {
            complete = true;
            break;
        }
        if line.starts_with("1.4 ") {
            break;
        }
        let Some((model, note)) = line.split_once('✔') else {
            if line.starts_with("EOS") || line.starts_with("PowerShot") {
                return Err(format!("missing camera control mark: {line}"));
            }
            continue;
        };
        let mut fields = match note.trim() {
            "" => String::new(),
            "*1" => ", \"remote\": false".into(),
            _ => return Err(format!("unknown camera note: {line}")),
        };
        let mut name = model.trim();
        if let Some((base, requirement)) = name.split_once('(') {
            let firmware = requirement
                .strip_prefix("Firmware version ")
                .and_then(|s| s.strip_suffix(" or later)"))
                .ok_or_else(|| format!("unknown firmware requirement: {line}"))?;
            fields.push_str(&format!(", \"firmware\": {}", serde_json::json!(firmware)));
            name = base.trim();
        }
        // Canon omits a slash in the 8000D row and varies capitalization by region.
        let name = name
            .replace("T6sEOS", "T6s / EOS")
            .replace("REBEL", "Rebel")
            .replace("KISS", "Kiss")
            .replace("Xsi", "XSi");
        let name = name
            .split('/')
            .map(str::trim)
            .collect::<Vec<_>>()
            .join(" / ")
            .replace(" / EOS ", " / ");
        if name.is_empty() || models.insert(name.clone(), fields).is_some() {
            return Err(format!("empty or duplicate camera: {name}"));
        }
    }
    if !complete || models.is_empty() {
        return Err("incomplete camera table or changed remote capture footnote".into());
    }
    let rows = models
        .into_iter()
        .map(|(name, fields)| format!("    {{\"name\": {}{fields}}}", serde_json::json!(name)))
        .collect::<Vec<_>>()
        .join(",\n");
    Ok(format!(
        "{{\n  \"version\": {},\n  \"date\": {},\n  \"models\": [\n{rows}\n  ]\n}}\n",
        serde_json::json!(version),
        serde_json::json!(date)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "EDSDK 13.20.21 API
1.3 Supported Cameras .... 16
1.3 Supported Cameras
The following models are supported as of May 2026.
PowerShot Example (Firmware version 1.2.3 or later) ✔
EOS M ✔ *1
EOS 8000D / EOS REBEL T6sEOS 760D ✔
*1 Remote capture functions are not supported.
1.4 Installing EDSDK
EOS Outside the table ✔";

    #[test]
    fn extracts_sorted_models_and_exceptions() {
        let data: serde_json::Value = serde_json::from_str(&generate(TABLE).unwrap()).unwrap();
        assert_eq!(
            data,
            serde_json::json!({
                "version": "13.20.21",
                "date": "May 2026",
                "models": [
                    {"name": "EOS 8000D / Rebel T6s / 760D"},
                    {"name": "EOS M", "remote": false},
                    {"name": "PowerShot Example", "firmware": "1.2.3"}
                ]
            })
        );
    }

    #[test]
    fn rejects_changed_or_incomplete_tables() {
        for (from, to) in [
            ("✔ *1", "✔ *2"),
            ("✔", ""),
            ("not supported", "limited"),
            ("or later", "only"),
            ("EOS M ✔", "EOS M ✔\nEOS M ✔"),
        ] {
            assert!(generate(&TABLE.replace(from, to)).is_err(), "{from}");
        }
    }
}
