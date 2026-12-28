//! Larp-Vannum's own launcher commands: the PC the settings advice is for, the measuring
//! switch of the game program and the logs zip.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use serde::Serialize;

use crate::{Reply, reply};

/// What the settings advice is worked out from, beside `hardware_info`'s card.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemProfile {
    cpu: String,
    physical_cores: usize,
    logical_cores: usize,
    ram_bytes: u64,
}

#[cfg(windows)]
fn cpu_name() -> Option<String> {
    let key = r"HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0";
    crate::platform::checks::reg_value(key, "ProcessorNameString").map(|s| s.trim().to_owned())
}

#[cfg(not(windows))]
fn cpu_name() -> Option<String> {
    let text = std::fs::read_to_string("/proc/cpuinfo").ok()?;
    text.lines().find_map(|l| l.strip_prefix("model name")?.split_once(':').map(|(_, v)| v.trim().to_owned()))
}

#[cfg(windows)]
fn physical_cores() -> Option<usize> {
    use windows::Win32::System::SystemInformation::{
        GetLogicalProcessorInformation, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION,
    };
    let size = std::mem::size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION>();
    let mut len = 0u32;
    // SAFETY: a first call with no buffer only reports the length it needs.
    let _ = unsafe { GetLogicalProcessorInformation(None, &mut len) };
    let count = len as usize / size;
    ensure_some(count > 0)?;
    // SAFETY: plain data; every field is valid as zero.
    let mut buf: Vec<SYSTEM_LOGICAL_PROCESSOR_INFORMATION> = vec![unsafe { std::mem::zeroed() }; count];
    // SAFETY: the buffer holds `len` bytes.
    unsafe { GetLogicalProcessorInformation(Some(buf.as_mut_ptr()), &mut len) }.ok()?;
    let filled = (len as usize / size).min(count);
    Some(buf[..filled].iter().filter(|i| i.Relationship == RelationProcessorCore).count()).filter(|&n| n > 0)
}

#[cfg(windows)]
fn ensure_some(ok: bool) -> Option<()> {
    ok.then_some(())
}

#[cfg(not(windows))]
fn physical_cores() -> Option<usize> {
    None
}

#[cfg(windows)]
fn ram_bytes() -> u64 {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut memory = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: GlobalMemoryStatusEx fills the sized memory structure.
    if unsafe { GlobalMemoryStatusEx(&mut memory) }.is_ok() { memory.ullTotalPhys } else { 0 }
}

#[cfg(not(windows))]
fn ram_bytes() -> u64 {
    std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|t| t.lines().find_map(|l| l.strip_prefix("MemTotal:")?.trim().trim_end_matches("kB").trim().parse::<u64>().ok()))
        .map_or(0, |kb| kb * 1024)
}

#[tauri::command]
pub(crate) async fn system_profile() -> Reply<SystemProfile> {
    tauri::async_runtime::spawn_blocking(|| {
        let logical = std::thread::available_parallelism().map_or(0, usize::from);
        SystemProfile {
            cpu: cpu_name().unwrap_or_default(),
            physical_cores: physical_cores().unwrap_or(logical / 2).max(1),
            logical_cores: logical,
            ram_bytes: ram_bytes(),
        }
    })
    .await
    .map_err(|e| e.to_string())
}

/// The folder of the game program, where `measure.txt` and `collect-logs.ps1` are.
fn program_dir(larp_exe: &Path) -> Result<PathBuf> {
    ensure!(larp_exe.is_absolute() && larp_exe.is_file(), "Pick the Vannum program first (Settings, Folders).");
    larp_exe.parent().map(Path::to_owned).context("The program has no folder")
}

const MEASURE: &str = "measure.txt";

/// Whether the next start of the game is a measuring run (`apps/larp` `preset.rs`).
#[tauri::command]
pub(crate) fn measure_state(larp_exe: PathBuf) -> Reply<bool> {
    reply(program_dir(&larp_exe).map(|dir| dir.join(MEASURE).is_file()))
}

/// How many starts of the game the test run has had (its rounds A, B, C go in turn).
#[tauri::command]
pub(crate) fn measure_starts(larp_exe: PathBuf) -> Reply<u32> {
    reply(program_dir(&larp_exe).map(|dir| {
        std::fs::read_to_string(dir.join("measure-round.txt")).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0)
    }))
}

#[tauri::command]
pub(crate) fn set_measure(larp_exe: PathBuf, on: bool) -> Reply<bool> {
    reply((|| {
        let file = program_dir(&larp_exe)?.join(MEASURE);
        if on {
            std::fs::write(&file, "Measuring is on. The launcher's Test page or MEASURE-OFF.cmd turns it off.\r\n")
                .with_context(|| format!("Writing {}", file.display()))?;
            // A new test run starts at its first round (A, then B: one per start of the game).
            let _ = std::fs::remove_file(program_dir(&larp_exe)?.join("measure-round.txt"));
        } else if file.exists() {
            std::fs::remove_file(&file).with_context(|| format!("Removing {}", file.display()))?;
        }
        Ok(on)
    })())
}

/// Runs `collect-logs.ps1` beside the program and returns where it put the zip.
#[tauri::command]
pub(crate) async fn collect_logs(larp_exe: PathBuf) -> Reply<String> {
    tauri::async_runtime::spawn_blocking(move || {
        reply((|| {
            let script = program_dir(&larp_exe)?.join("collect-logs.ps1");
            ensure!(script.is_file(), "collect-logs.ps1 is missing beside the program. Reinstall Vannum.");
            let out = crate::process::command("powershell.exe")
                .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
                .arg(&script)
                .output()
                .context("Starting PowerShell")?;
            let text = String::from_utf8_lossy(&out.stdout);
            zip_line(&text).map(str::to_owned).with_context(|| {
                let err = String::from_utf8_lossy(&out.stderr);
                format!("The logs could not be collected. {}", err.lines().next().unwrap_or("").trim())
            })
        })())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn zip_line(text: &str) -> Option<&str> {
    text.lines().find_map(|l| l.trim().strip_prefix("ZIP=")).filter(|p| !p.is_empty())
}

/// Opens the folder that holds `path` (the logs zip).
#[tauri::command]
pub(crate) fn open_containing(path: PathBuf) -> Reply<()> {
    reply((|| {
        ensure!(path.is_absolute() && path.exists(), "{} is not there", path.display());
        crate::open_directory(path.parent().context("No folder")?)
    })())
}

// ---------------------------------------------------------------------------
// F10 > Vannum in the launcher: the same switches, read from the game's own source, and
// the same file (`vannum-choices.ini` beside the program), which the game reads at start.
// ---------------------------------------------------------------------------

const SWITCH_SOURCE: &str = include_str!("../../../crates/larp-gpu/src/vannum.rs");
const CHOICES_FILE: &str = "vannum-choices.ini";
const PRESET_FILE: &str = "vannum.ini";

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VannumSwitch {
    key: String,
    label: String,
    about: String,
    choices: Vec<(String, String)>,
    live: bool,
    /// What the next start goes by: the player's pick, else `vannum.ini`, else the program's own.
    value: String,
    /// Whether `value` is the player's own pick.
    chosen: bool,
}

fn quoted(text: &str) -> Option<(&str, &str)> {
    let rest = text.trim_start().strip_prefix('"')?;
    let end = rest.find('"')?;
    Some((&rest[..end], &rest[end + 1..]))
}

fn field<'a>(block: &'a str, name: &str) -> Option<&'a str> {
    let at = block.find(&format!("{name}: "))?;
    Some(&block[at + name.len() + 2..])
}

/// The switches as `larp-gpu` lists them.
fn catalog() -> Vec<VannumSwitch> {
    let Some(start) = SWITCH_SOURCE.find("pub const SWITCHES") else { return Vec::new() };
    let body = &SWITCH_SOURCE[start..];
    let body = &body[..body.find("\n];").unwrap_or(body.len())];
    body.split("Switch {")
        .skip(1)
        .filter_map(|block| {
            let key = field(block, "key")?;
            let key = match quoted(key) {
                Some((k, _)) => k.to_owned(),
                None if key.starts_with("MASTER") => "LARP_VANNUM".to_owned(),
                None if key.starts_with("STREAM_BUDGET") => "stream_budget".to_owned(),
                None => return None,
            };
            let choices_text = field(block, "choices")?;
            let choices = if choices_text.starts_with("ON_OFF") {
                vec![("0".into(), "off".into()), ("1".into(), "on".into())]
            } else {
                let list = &choices_text[..choices_text.find(']')?];
                let mut out = Vec::new();
                let mut rest = list;
                while let Some(open) = rest.find('(') {
                    let (a, after) = quoted(&rest[open + 1..])?;
                    let (b, after) = quoted(after.trim_start().strip_prefix(',')?)?;
                    out.push((a.to_owned(), b.to_owned()));
                    rest = after;
                }
                out
            };
            Some(VannumSwitch {
                key,
                label: quoted(field(block, "label")?)?.0.to_owned(),
                about: quoted(field(block, "about")?)?.0.to_owned(),
                live: field(block, "live")?.trim_start().starts_with("true"),
                value: quoted(field(block, "unset")?)?.0.to_owned(),
                chosen: false,
                choices,
            })
        })
        .collect()
}

fn ini(text: &str) -> Vec<(String, String)> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with([';', '#', '[']))
        .filter_map(|l| {
            let body = l.find(" ;").or_else(|| l.find(" #")).map_or(l, |at| &l[..at]);
            let (k, v) = body.split_once('=')?;
            Some((k.trim().to_owned(), v.trim().to_owned()))
        })
        .collect()
}

fn switches_in(dir: &Path) -> Vec<VannumSwitch> {
    let preset = std::fs::read_to_string(dir.join(PRESET_FILE)).map(|t| ini(&t)).unwrap_or_default();
    let picks = std::fs::read_to_string(dir.join(CHOICES_FILE)).map(|t| ini(&t)).unwrap_or_default();
    let mut all = catalog();
    for s in &mut all {
        let known = |v: &String| s.choices.iter().any(|c| &c.0 == v);
        if let Some((_, v)) = picks.iter().rev().find(|(k, v)| k == &s.key && known(v)) {
            s.value = v.clone();
            s.chosen = true;
        } else if let Some((_, v)) = preset.iter().rev().find(|(k, v)| k == &s.key && known(v)) {
            s.value = v.clone();
        }
    }
    all
}

fn write_pick(dir: &Path, key: &str, value: &str) -> Result<Vec<VannumSwitch>> {
    let all = catalog();
    let switch = all.iter().find(|s| s.key == key).context("Not a Vannum switch")?;
    ensure!(switch.choices.iter().any(|c| c.0 == value), "{value} is not a choice of {}", switch.label);
    let file = dir.join(CHOICES_FILE);
    let mut picks: Vec<(String, String)> = std::fs::read_to_string(&file)
        .map(|t| ini(&t))
        .unwrap_or_default()
        .into_iter()
        .filter(|(k, v)| k != key && all.iter().any(|s| &s.key == k && s.choices.iter().any(|c| &c.0 == v)))
        .collect();
    picks.push((key.to_owned(), value.to_owned()));
    picks.sort();
    let mut text = String::from(
        "; Made by F10 > Vannum or the launcher. These win over vannum.ini and stay after an update.\n\
         ; Delete this file to go back to what Vannum recommends.\n",
    );
    for (k, v) in picks {
        text.push_str(&format!("{k} = {v}\n"));
    }
    std::fs::write(&file, text).with_context(|| format!("Writing {}", file.display()))?;
    Ok(switches_in(dir))
}

#[tauri::command]
pub(crate) fn vannum_switches(larp_exe: PathBuf) -> Reply<Vec<VannumSwitch>> {
    reply(program_dir(&larp_exe).map(|dir| switches_in(&dir)))
}

#[tauri::command]
pub(crate) fn set_vannum_switch(larp_exe: PathBuf, key: String, value: String) -> Reply<Vec<VannumSwitch>> {
    reply(program_dir(&larp_exe).and_then(|dir| write_pick(&dir, &key, &value)))
}

#[tauri::command]
pub(crate) fn reset_vannum_switches(larp_exe: PathBuf) -> Reply<Vec<VannumSwitch>> {
    reply((|| {
        let dir = program_dir(&larp_exe)?;
        let file = dir.join(CHOICES_FILE);
        if file.exists() {
            std::fs::remove_file(&file).with_context(|| format!("Removing {}", file.display()))?;
        }
        Ok(switches_in(&dir))
    })())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_switch_of_the_game_is_read_from_its_source() {
        let all = catalog();
        let listed = SWITCH_SOURCE.matches("    Switch {\n").count();
        assert_eq!(all.len(), listed);
        assert!(all.len() >= 14);
        let master = &all[0];
        assert_eq!((master.key.as_str(), master.value.as_str()), ("LARP_VANNUM", "1"));
        assert!(all.iter().any(|s| s.key == "stream_budget" && s.choices.len() == 4));
        let light = all.iter().find(|s| s.key == "LARP_LIGHT_PROGRAMS").unwrap();
        assert!(light.live && light.choices[1] == ("light".to_owned(), "lighter".to_owned()));
        for s in &all {
            assert!(!s.label.is_empty() && !s.about.is_empty() && s.choices.len() >= 2, "{s:?}");
        }
    }

    #[test]
    fn a_pick_wins_over_the_preset_and_is_written_as_the_game_reads_it() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        std::fs::write(dir.join(PRESET_FILE), "; note\nstream_budget = 2459\nLARP_LIGHT_PROGRAMS = light ; why\n").unwrap();
        let get = |all: &[VannumSwitch], key: &str| all.iter().find(|s| s.key == key).cloned().unwrap();
        let all = switches_in(dir);
        assert_eq!((get(&all, "stream_budget").value.as_str(), get(&all, "stream_budget").chosen), ("2459", false));
        assert_eq!(get(&all, "LARP_LIGHT_PROGRAMS").value, "light");
        let all = write_pick(dir, "stream_budget", "2800").unwrap();
        assert!(get(&all, "stream_budget").chosen && get(&all, "stream_budget").value == "2800");
        let all = write_pick(dir, "stream_budget", "2000").unwrap();
        assert_eq!(get(&all, "stream_budget").value, "2000");
        let text = std::fs::read_to_string(dir.join(CHOICES_FILE)).unwrap();
        assert_eq!(text.matches("stream_budget = ").count(), 1);
        assert!(write_pick(dir, "stream_budget", "9999").is_err());
        assert!(write_pick(dir, "PATH", "x").is_err());
    }

    #[test]
    fn the_zip_line_is_found_among_the_scripts_words() {
        assert_eq!(zip_line("ZIP=C:\\Users\\you\\Desktop\\vannum-logs.zip\r\nDone"), Some("C:\\Users\\you\\Desktop\\vannum-logs.zip"));
        assert_eq!(zip_line("No game logs yet."), None);
        assert_eq!(zip_line("ZIP=\n"), None);
    }

    #[test]
    fn measuring_is_a_file_beside_the_program() {
        let temp = tempfile::tempdir().unwrap();
        let exe = temp.path().join("vodka.exe");
        std::fs::write(&exe, b"x").unwrap();
        assert_eq!(measure_state(exe.clone()), Ok(false));
        assert_eq!(set_measure(exe.clone(), true), Ok(true));
        assert_eq!(measure_state(exe.clone()), Ok(true));
        assert_eq!(set_measure(exe.clone(), false), Ok(false));
        assert_eq!(measure_state(exe.clone()), Ok(false));
        assert!(measure_state(PathBuf::from("vodka.exe")).is_err());
    }
}
