//! Larp-Vannum's start-up preset: `vannum.ini` beside the executable.
//!
//! The same file applies whichever launcher starts the program (ours,
//! Americas Launcher, a shortcut), because the program reads it itself.
//! What the environment or the command line already says always wins, so a
//! launcher's own options and a one-off test are never overridden.
//!
//! ```ini
//! ; a comment
//! card_budget = 7000
//! LARP_ALIAS_TILED = 1
//! ```

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// What the file asks for that is an option of `run`, not a variable.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Preset {
    /// `card_budget`: the video memory limit in MB.
    pub(crate) card_budget: Option<u64>,
    /// `stream_budget`: the streamed texture target in MB.
    pub(crate) stream_budget: Option<u64>,
    /// The variables the file sets.
    vars: Vec<(String, String)>,
    /// Lines that were not understood, for the log.
    refused: Vec<String>,
}

const FILE: &str = "vannum.ini";

impl Preset {
    fn parse(text: &str) -> Self {
        let mut preset = Self::default();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with([';', '#', '[']) {
                continue;
            }
            // Only a spaced mark starts a comment: paths may hold a `#`.
            let body = line.find(" ;").or_else(|| line.find(" #")).map_or(line, |at| &line[..at]);
            let Some((key, value)) = body.split_once('=').map(|(k, v)| (k.trim(), v.trim())) else {
                preset.refused.push(line.to_owned());
                continue;
            };
            let megabytes = || value.parse::<u64>().ok().filter(|&mb| mb > 0);
            match key {
                _ if value.is_empty() || value.eq_ignore_ascii_case("default") => {}
                "card_budget" if megabytes().is_some() => preset.card_budget = megabytes(),
                "stream_budget" if megabytes().is_some() => preset.stream_budget = megabytes(),
                _ if key.starts_with("LARP_")
                    && key.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_') =>
                {
                    preset.vars.push((key.to_owned(), value.to_owned()));
                }
                _ => preset.refused.push(line.to_owned()),
            }
        }
        preset
    }

    /// The runtime folders beside the executable, for a launcher that does not
    /// name them: without `LARP_FSR_PATH` there is no FSR at all.
    fn runtime_folders(&mut self, dir: &Path) {
        for (key, name, library) in [
            ("LARP_FSR_PATH", "fsr", "amd_fidelityfx_loader_dx12.dll"),
            ("LARP_XESS_PATH", "xess", "libxess.dll"),
        ] {
            let folder = dir.join(name);
            if folder.join(library).is_file()
                && !self.vars.iter().any(|(k, _)| k == key)
                && let Some(folder) = folder.to_str()
            {
                self.vars.push((key.to_owned(), folder.to_owned()));
            }
        }
    }

    /// The variables to set: those nothing has set already.
    fn missing(&self, has: impl Fn(&str) -> Option<OsString>) -> Vec<&(String, String)> {
        self.vars.iter().filter(|(key, _)| has(key).is_none_or(|v| v.is_empty())).collect()
    }

    /// Says in the log what applied. Call once logging runs.
    pub(crate) fn log(&self) {
        tracing::info!(
            version = env!("VANNUM_VERSION"),
            card_budget = self.card_budget,
            stream_budget = self.stream_budget,
            variables = ?self.vars.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>(),
            "Larp-Vannum, built on VODKA: preset read (the environment and the command line win over it)"
        );
        for line in &self.refused {
            tracing::warn!(line, "{FILE}: line not understood, ignored");
        }
    }
}

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_owned)
}

/// Reads the preset and sets its variables. The first thing `main` does:
/// many settings are read once, and no other thread may run yet.
pub(crate) fn apply() -> Preset {
    let Some(dir) = exe_dir() else { return Preset::default() };
    let text = std::fs::read_to_string(dir.join(FILE)).unwrap_or_default();
    let mut preset = Preset::parse(&text);
    preset.runtime_folders(&dir);
    for (key, value) in preset.missing(|key| std::env::var_os(key)) {
        // SAFETY: called first in `main`, before any other thread is started.
        unsafe { std::env::set_var(key, value) };
    }
    preset
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_options_variables_and_comments() {
        let p = Preset::parse(
            "\u{feff}; rig preset\n[memory]\ncard_budget = 7000 ; MB\nstream_budget = default\n\
             LARP_ALIAS_TILED = 1\nLARP_MODS_DIR = C:\\a#b\n",
        );
        assert_eq!((p.card_budget, p.stream_budget), (Some(7000), None));
        assert_eq!(
            p.vars,
            [("LARP_ALIAS_TILED".into(), "1".into()), ("LARP_MODS_DIR".into(), "C:\\a#b".into())]
        );
        assert!(p.refused.is_empty());
    }

    #[test]
    fn refuses_what_is_not_ours_to_set() {
        let p = Preset::parse("PATH = C:\\x\ncard_budget = lots\ncard_budget = 0\nnonsense\nLARP_bad = 1");
        assert_eq!(p.refused.len(), 5);
        assert!(p.vars.is_empty() && p.card_budget.is_none());
    }

    #[test]
    fn the_environment_wins() {
        let p = Preset::parse("LARP_A = 1\nLARP_B = 2\nLARP_C = 3");
        let set = p.missing(|k| match k {
            "LARP_A" => Some("9".into()),
            "LARP_B" => Some("".into()),
            _ => None,
        });
        assert_eq!(set.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(), ["LARP_B", "LARP_C"]);
    }
}
