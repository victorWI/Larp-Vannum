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

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use larp_gpu::vannum;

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
    /// The round of a test run ([`ROUNDS`]).
    round: Option<char>,
    /// A round's variables, set whatever the environment says.
    forced: Vec<(String, String)>,
}

const FILE: &str = "vannum.ini";
/// The starts of the game so far in a test run (the launcher removes it when the run is turned on).
pub(crate) const ROUND_FILE: &str = "measure-round.txt";
/// The rounds of a test run, one per start, in turn.
const ROUNDS: [(char, &[(&str, &str)]); 5] = [
    ('A', &[]),
    ('B', &[("LARP_COPY_WAIT_ON_CPU", "1")]),
    ('C', &[("LARP_PRELUDE_UPLOADS", "1")]),
    // 0.5.17's round C had no effect: the three added recording threads turn the title's own
    // async compute off (`subrender`), so its compute never reached the queue. D keeps the
    // title's five threads and its async compute; E the five threads alone, to tell the two apart.
    ('D', &[("LARP_SUBRENDER_WORKERS", "5"), ("LARP_ASYNC_COMPUTE", "1")]),
    ('E', &[("LARP_SUBRENDER_WORKERS", "5")]),
];
/// While this file is beside the executable, the run is a measuring run:
/// the card's time is summed by what ran and said in the log every few
/// seconds. `MEASURE-ON.cmd` makes it, `MEASURE-OFF.cmd` deletes it.
const MEASURE: &str = "measure.txt";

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

    /// The player's picks of F10 > Vannum (`larp_gpu::vannum`), which win over the file; with
    /// its first switch off nothing of the file applies and the program runs as VODKA does.
    fn choices(&mut self, picks: &BTreeMap<String, String>) {
        if picks.get(vannum::MASTER).is_some_and(|v| v == "0") {
            *self = Self { refused: std::mem::take(&mut self.refused), ..Self::default() };
            self.vars.push((vannum::MASTER.to_owned(), "0".to_owned()));
            return;
        }
        for (key, value) in picks {
            if key == vannum::STREAM_BUDGET {
                self.stream_budget = value.parse().ok();
            } else {
                self.vars.retain(|(k, _)| k != key);
                self.vars.push((key.clone(), value.clone()));
            }
        }
        if let Some(mb) = self.stream_budget {
            self.vars.push((vannum::STREAM_BUDGET_IS.to_owned(), mb.to_string()));
        }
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

    /// The log of a game run, in `logs` beside the executable whichever
    /// launcher starts it. The one before is kept: each start replaces its own.
    /// Nothing is written for the launcher's own calls (shader preparation,
    /// checks), which would push the last game's log out.
    fn logs(&mut self, dir: &Path, measuring: bool) {
        let logs = dir.join("logs");
        if std::fs::create_dir_all(&logs).is_err() {
            return;
        }
        let round = self.round.map(|r| format!("vannum-measure-{r}"));
        let name = if measuring { round.as_deref().unwrap_or("vannum-measure") } else { "vannum-game" };
        let log = logs.join(format!("{name}.log"));
        let _ = std::fs::rename(&log, logs.join(format!("{name}-previous.log")));
        self.default_var("LARP_LOG_FILE", &log);
    }

    /// A measuring run: the card's time by program (`crate::cardzones` in
    /// `larp-gpu`), under the names of `shader-names.tsv`.
    fn measure(&mut self, dir: &Path) {
        // 0.5.19: five starts of the game in a test run, each with its own log
        // (`vannum-measure-A.log` and so on), for what can only be chosen at a start: A as the
        // player has it, B the processor waiting for the uploads where the card is busy
        // (`LARP_COPY_WAIT_ON_CPU`), C the uploads in the frame's own submission
        // (`LARP_PRELUDE_UPLOADS`), D and E below. (0.5.17 tried submit-ahead, async compute and frame overlap:
        // none was faster.) A round's choices win over the launcher's (its async compute
        // switch sets `LARP_ASYNC_COMPUTE=0`). The launcher starts the count again when the test
        // run is turned on. (0.5.15 switched four things while the player drove; with the
        // recording raised and the title's threads on primary cores the game froze for two
        // seconds, so nothing is switched while playing any more.)
        let file = dir.join(ROUND_FILE);
        let count: u32 = std::fs::read_to_string(&file).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
        let _ = std::fs::write(&file, (count + 1).to_string());
        let round = ROUNDS[(count as usize) % ROUNDS.len()];
        self.round = Some(round.0);
        for &(key, value) in round.1 {
            self.vars.retain(|(k, _)| k != key);
            self.forced.push((key.into(), value.into()));
        }
        self.vars.retain(|(key, _)| key != "LARP_CARD_TIMES");
        self.vars.push(("LARP_CARD_TIMES".into(), "1".into()));
        // Two choices by turns (`larp_gpu::abtest`), unless the file has it off.
        if !self.vars.iter().any(|(key, _)| key == "LARP_AB_TEST") {
            self.vars.push(("LARP_AB_TEST".into(), "1".into()));
        }
        self.default_var("LARP_SHADER_NAMES", &dir.join("shader-names.tsv"));
        // 0.5.11: more of what VODKA can say, all in the one run, unless the file sets it.
        // Late textures (one line for a read waiting over two seconds), what long frames went
        // on, the card's memory every ten seconds, the unpacked-data cache, and streaming
        // pressure. Lines in the log only: nothing the game does changes.
        for (key, value) in [
            ("LARP_TEXEVENTS_WAIT_LOG", "1"),
            ("LARP_LOG_HITCH_DETAIL", "1"),
            ("LARP_MEM_LOG", "1"),
            ("LARP_INFLATE_STATS", "1"),
            ("LARP_LOG_STREAM_PRESSURE", "1"),
        ] {
            if !self.vars.iter().any(|(k, _)| k == key) {
                self.vars.push((key.into(), value.into()));
            }
        }
    }

    /// `key` as a path, unless the file sets it.
    fn default_var(&mut self, key: &str, path: &Path) {
        if !self.vars.iter().any(|(k, _)| k == key)
            && let Some(path) = path.to_str()
        {
            self.vars.push((key.to_owned(), path.to_owned()));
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
            test_round = self.round.map(String::from),
            card_budget = self.card_budget,
            stream_budget = self.stream_budget,
            variables = ?self.vars.iter().chain(&self.forced).map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>(),
            "Larp-Vannum, built on VODKA: preset read (the environment and the command line win over it)"
        );
        for line in &self.refused {
            tracing::warn!(line, "{FILE}: line not understood, ignored");
        }
        #[cfg(vannum_pgo)]
        match PROFILE_FILE.get() {
            Some(file) => {
                tracing::warn!(file = file.as_str(), "instrumented build: slow, counts what runs (scripts/PGO.md)")
            }
            None => tracing::error!("instrumented build: no file name for the counts, nothing is saved"),
        }
    }
}

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_owned)
}

/// Where an instrumented build (`build-release.ps1 -ProfileGenerate`, scripts/PGO.md) keeps
/// its counts: `logs` beside the executable, for `collect-logs.ps1`. With `%m` every start of
/// the same build adds to one file (the runtime locks it), so a long play stays one file.
#[cfg(any(test, vannum_pgo))]
const PROFILE_NAME: &str = "vodka-%m.profraw";

#[cfg(test)]
fn profile_file(dir: &Path) -> PathBuf {
    dir.join("logs").join(PROFILE_NAME)
}

/// The file the counts go to, once named ([`count_profile`]).
#[cfg(vannum_pgo)]
static PROFILE_FILE: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Held while the counts are written. The last write keeps it, so the process never ends during
/// one: a file cut short would refuse every later write to it.
#[cfg(vannum_pgo)]
static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());

// compiler-rt's profile runtime, linked in by `-C profile-generate`.
#[cfg(vannum_pgo)]
unsafe extern "C" {
    fn __llvm_profile_set_filename(pattern: *const std::ffi::c_char);
    fn __llvm_profile_write_file() -> std::ffi::c_int;
    fn __llvm_profile_reset_counters();
}

/// Adds the counts to the file and starts them again from nothing, as the next write adds again.
/// Call with [`WRITING`] held. A failed write keeps them for the next.
#[cfg(vannum_pgo)]
fn write_counts() {
    // SAFETY: the runtime's own calls, one at a time.
    if unsafe { __llvm_profile_write_file() } == 0 {
        unsafe { __llvm_profile_reset_counters() };
    }
}

/// The last write, just before the process ends (`larp_hle` lifecycle). Waits about six seconds
/// at most for a write under way (a fat-LTO profile is read, merged and rewritten), well inside
/// the 20 s exit watchdog. Once only: a second call returns at once.
#[cfg(vannum_pgo)]
fn last_counts() {
    static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if DONE.swap(true, std::sync::atomic::Ordering::AcqRel) {
        return;
    }
    for _ in 0..400 {
        let held = match WRITING.try_lock() {
            Ok(held) => held,
            Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                std::thread::sleep(std::time::Duration::from_millis(10));
                continue;
            }
        };
        write_counts();
        std::mem::forget(held);
        return;
    }
}

/// `dir` in letters the C runtime's narrow file names surely carry: the short (8.3) name when
/// the folder has others (the install folder holds the Windows user name).
#[cfg(vannum_pgo)]
fn narrow(dir: &Path) -> Option<String> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    if let Some(plain) = dir.to_str().filter(|d| d.is_ascii()) {
        return Some(plain.to_owned());
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetShortPathNameW(long: *const u16, short: *mut u16, length: u32) -> u32;
    }
    let long: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut short = vec![0u16; 1024];
    // SAFETY: a NUL-terminated name and a buffer of the length given.
    let n = unsafe { GetShortPathNameW(long.as_ptr(), short.as_mut_ptr(), short.len() as u32) } as usize;
    if n == 0 || n >= short.len() {
        return None;
    }
    std::ffi::OsString::from_wide(&short[..n]).into_string().ok().filter(|d| d.is_ascii())
}

/// An instrumented build: names the file and writes the counts there every half minute and
/// once more as the process ends. `LLVM_PROFILE_FILE` cannot name it, as the runtime reads it
/// before `main`, and the runtime's own write at exit never comes for a game, which ends with
/// `ExitProcess` or `TerminateProcess`. (VODKA's `run.rs` wrote without starting the counts
/// again, counting early play twice.) Whether the file could be named. Call after the variables
/// are set and the allocator is tuned: it starts a thread.
#[cfg(vannum_pgo)]
pub(crate) fn count_profile() -> bool {
    let Some(logs) = exe_dir().map(|dir| dir.join("logs")) else { return false };
    let _ = std::fs::create_dir_all(&logs);
    let Some(file) = narrow(&logs).map(|logs| format!("{logs}\\{PROFILE_NAME}")) else { return false };
    let Ok(name) = std::ffi::CString::new(file.as_str()) else { return false };
    // SAFETY: a valid C string, which the runtime copies.
    unsafe { __llvm_profile_set_filename(name.as_ptr()) };
    let _ = PROFILE_FILE.set(file);
    larp_hle::modules::lifecycle::on_end_write_counts(last_counts);
    let _ = std::thread::Builder::new().name("larp: profile counts".into()).spawn(|| {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(30));
            let _held = WRITING.lock().unwrap_or_else(|e| e.into_inner());
            write_counts();
        }
    });
    true
}

/// Reads the preset and sets its variables. The first thing `main` does:
/// many settings are read once, and no other thread may run yet.
pub(crate) fn apply() -> Preset {
    let Some(dir) = exe_dir() else { return Preset::default() };
    let text = std::fs::read_to_string(dir.join(FILE)).unwrap_or_default();
    let mut preset = Preset::parse(&text);
    preset.choices(&vannum::read(&dir));
    preset.runtime_folders(&dir);
    if std::env::args_os().nth(1).is_some_and(|command| command == "run") {
        let measuring = dir.join(MEASURE).is_file();
        if measuring {
            preset.measure(&dir);
        }
        preset.logs(&dir, measuring);
    }
    for (key, value) in preset.missing(|key| std::env::var_os(key)) {
        // SAFETY: called first in `main`, before any other thread is started.
        unsafe { std::env::set_var(key, value) };
    }
    for (key, value) in &preset.forced {
        // SAFETY: as above.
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
    fn a_measuring_run_is_timed_and_each_log_keeps_the_one_before() {
        let dir = std::env::temp_dir().join(format!("vannum-preset-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let get = |p: &Preset, key: &str| p.vars.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
        let mut p = Preset::parse("LARP_CARD_TIMES = 0");
        p.measure(&dir);
        p.logs(&dir, true);
        assert_eq!(get(&p, "LARP_CARD_TIMES").as_deref(), Some("1"));
        assert_eq!(get(&p, "LARP_TEXEVENTS_WAIT_LOG").as_deref(), Some("1"));
        assert_eq!(get(&p, "LARP_AB_TEST").as_deref(), Some("1"));
        let log = PathBuf::from(get(&p, "LARP_LOG_FILE").unwrap());
        assert!(log.ends_with("logs/vannum-measure-A.log"));
        assert_eq!(get(&p, "LARP_SUBMIT_AHEAD"), None);
        assert!(p.forced.is_empty());
        std::fs::write(&log, "first").unwrap();
        let mut again = Preset::default();
        again.round = Some('A');
        again.logs(&dir, true);
        assert!(!log.exists());
        assert_eq!(std::fs::read_to_string(dir.join("logs/vannum-measure-A-previous.log")).unwrap(), "first");
        // The next starts are rounds B and C, then A again; their choices win over the launcher's.
        let forced = |p: &Preset, key: &str| p.forced.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
        let mut b = Preset::default();
        b.measure(&dir);
        assert_eq!(b.round, Some('B'));
        assert_eq!(forced(&b, "LARP_COPY_WAIT_ON_CPU").as_deref(), Some("1"));
        let mut c = Preset::parse("LARP_PRELUDE_UPLOADS = 0");
        c.measure(&dir);
        assert_eq!((c.round, forced(&c, "LARP_PRELUDE_UPLOADS").as_deref()), (Some('C'), Some("1")));
        assert_eq!(get(&c, "LARP_PRELUDE_UPLOADS"), None);
        let mut d = Preset::default();
        d.measure(&dir);
        assert_eq!((d.round, forced(&d, "LARP_ASYNC_COMPUTE").as_deref()), (Some('D'), Some("1")));
        assert_eq!(forced(&d, "LARP_SUBRENDER_WORKERS").as_deref(), Some("5"));
        let mut e = Preset::default();
        e.measure(&dir);
        assert_eq!((e.round, forced(&e, "LARP_ASYNC_COMPUTE")), (Some('E'), None));
        let mut a = Preset::default();
        a.measure(&dir);
        assert_eq!(a.round, Some('A'));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_players_picks_win_over_the_file_and_the_first_switch_turns_all_of_it_off() {
        let file = "card_budget = 7200\nstream_budget = 2459\nLARP_HEAP_DIRECT = 1\nLARP_INFLATE_CACHE_MB = 1024";
        let var = |p: &Preset, key: &str| p.vars.iter().filter(|(k, _)| k == key).map(|(_, v)| v.clone()).collect::<Vec<_>>();
        let mut p = Preset::parse(file);
        p.choices(&vannum::parse("LARP_HEAP_DIRECT = 0\nstream_budget = 2800"));
        assert_eq!((p.card_budget, p.stream_budget), (Some(7200), Some(2800)));
        assert_eq!(var(&p, "LARP_HEAP_DIRECT"), ["0"]);
        assert_eq!(var(&p, "LARP_INFLATE_CACHE_MB"), ["1024"]);
        assert_eq!(var(&p, vannum::STREAM_BUDGET_IS), ["2800"]);
        let mut p = Preset::parse(file);
        p.choices(&vannum::parse("LARP_VANNUM = 0\nLARP_HEAP_DIRECT = 1"));
        assert_eq!((p.card_budget, p.stream_budget), (None, None));
        assert_eq!(p.vars, [("LARP_VANNUM".to_owned(), "0".to_owned())]);
    }

    #[test]
    fn an_instrumented_build_counts_into_one_file_in_the_logs() {
        let file = profile_file(Path::new("C:/Vannum"));
        assert!(file.starts_with("C:/Vannum/logs"));
        // `%m` (one file for every start of the build), and the name `collect-logs.ps1` takes.
        let name = file.file_name().and_then(|n| n.to_str()).unwrap();
        assert!(name.contains("%m") && !name.contains("%p") && name.ends_with(".profraw"));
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
