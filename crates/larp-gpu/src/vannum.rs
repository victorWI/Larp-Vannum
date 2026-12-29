//! Larp-Vannum's own changes as switches: the page "Vannum" of F10.
//!
//! `vannum.ini` holds what is recommended and is replaced by every update. What the player
//! picks in the menu goes to [`FILE`] beside the program, which no update touches and which
//! wins over `vannum.ini` (`apps/larp` `preset` reads both). Most of it is read once, at the
//! start; the [`Switch::live`] ones change while the game runs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// The player's own picks, `key = value` a line.
pub const FILE: &str = "vannum-choices.ini";
/// `0`: none of `vannum.ini` and [`FILE`] applies, the program runs as VODKA made it.
pub const MASTER: &str = "LARP_VANNUM";
/// `stream_budget` is an option of the program and no variable: what it was is told in this.
pub const STREAM_BUDGET: &str = "stream_budget";
pub const STREAM_BUDGET_IS: &str = "LARP_VANNUM_STREAM_BUDGET";

pub struct Switch {
    /// The name in `vannum.ini` and [`FILE`].
    pub key: &'static str,
    pub label: &'static str,
    pub about: &'static str,
    /// The value in the file and how the menu calls it.
    pub choices: &'static [(&'static str, &'static str)],
    /// What the program does without the key.
    unset: &'static str,
    pub live: bool,
}

const ON_OFF: &[(&str, &str)] = &[("0", "off"), ("1", "on")];

pub const SWITCHES: &[Switch] = &[
    Switch {
        key: MASTER,
        label: "All Vannum changes",
        about: "Off runs the game as plain VODKA, to compare. The choices below are kept.",
        choices: ON_OFF,
        unset: "1",
        live: false,
    },
    Switch {
        key: "LARP_LIGHT_PROGRAMS",
        label: "Light programs",
        about: "How the programs of bounced light are built. Lighter is the fastest. Dark spots in places? Try in between.",
        choices: &[("vodka", "VODKA"), ("light", "lighter"), ("balanced", "in between")],
        unset: "vodka",
        live: true,
    },
    Switch {
        // As `crate::tuning::SWITCH`; written out for the launcher, which reads this list.
        key: "LARP_TUNED_PROGRAMS",
        label: "Tested programs",
        about: "Runs the fastest build of each heavy program that the program test found on this card. Nothing before a test.",
        choices: ON_OFF,
        unset: "1",
        live: true,
    },
    Switch {
        key: "LARP_AUTO_DETAIL",
        label: "Automatic draw distance",
        about: "Under this frame rate, far objects and grass go down to 70 percent. They can pop in and out.",
        choices: &[("0", "off"), ("30", "under 30 fps"), ("40", "under 40 fps"), ("60", "under 60 fps")],
        unset: "0",
        live: true,
    },
    Switch {
        key: "LARP_RT_SPREAD_UPDATES",
        label: "Lighter moving reflections",
        about: "People in reflections are updated every second frame. Off: every frame.",
        choices: ON_OFF,
        unset: "0",
        live: true,
    },
    Switch {
        key: "LARP_HEAP_DIRECT",
        label: "Direct writes to the card",
        about: "Small updates go straight into video memory. Needs Windows 11 24H2 or newer and Smart Access Memory.",
        choices: &[("0", "off"), ("1", "on"), ("2", "finer (test)")],
        unset: "0",
        live: true,
    },
    Switch {
        key: "LARP_ALIAS_OVERLAP_LIMIT",
        label: "Picture memory",
        about: "Compact saves about 800 MB of video memory, as LarpCity does. Pick spread if water edges show coloured lines.",
        choices: &[("0", "compact"), ("1", "spread")],
        unset: "1",
        live: false,
    },
    Switch {
        key: "LARP_COPY_CAP_MB",
        label: "Game data on the card",
        about: "New game data goes to video memory until this much is in use. After that the card reads it from normal RAM.",
        choices: &[("0", "up to 5.2 GB"), ("5800", "up to 5.8 GB"), ("6500", "up to 6.5 GB"), ("6800", "up to 6.8 GB")],
        unset: "0",
        live: false,
    },
    Switch {
        key: STREAM_BUDGET,
        label: "Texture memory",
        about: "Video memory for textures. More is sharper, too much makes the game stutter.",
        choices: &[("2000", "2.0 GB"), ("2459", "2.4 GB"), ("2800", "2.8 GB"), ("3200", "3.2 GB")],
        unset: "",
        live: false,
    },
    Switch {
        key: "LARP_STREAM_STEADY",
        label: "Steady texture memory",
        about: "Holds that amount for the whole run. Off: it grows while you move.",
        choices: ON_OFF,
        unset: "0",
        live: false,
    },
    Switch {
        key: "LARP_STREAM_ROOM",
        label: "Extra texture room",
        about: "Lets steady texture memory borrow free video memory, and give it back. For pop-in and the map.",
        choices: &[("0", "none"), ("512", "0.5 GB"), ("768", "0.75 GB"), ("1024", "1 GB")],
        unset: "0",
        live: false,
    },
    Switch {
        key: "LARP_RESIDENCY_PRIORITY",
        label: "Memory priorities",
        about: "Tells Windows what has to stay in video memory when it gets full.",
        choices: ON_OFF,
        unset: "0",
        live: false,
    },
    Switch {
        key: "LARP_ALIAS_KEEP_HEAP",
        label: "Stay fast after a freeze",
        about: "Keeps the picture's memory on the card after a setting that freezes for a moment.",
        choices: ON_OFF,
        unset: "1",
        live: false,
    },
    Switch {
        key: "LARP_PRELOAD_NO_DEPTH",
        label: "Shaders loaded at start",
        about: "Only those you used before saves video memory. A new place can hitch once.",
        choices: &[("drawn", "used before"), ("auto", "all")],
        unset: "auto",
        live: false,
    },
    Switch {
        key: "LARP_D16_BIAS",
        label: "Headlight shadows",
        about: "On stops shadows rippling on roads under headlights (fix from larp-more-better). Off: as VODKA draws them.",
        choices: ON_OFF,
        unset: "1",
        live: false,
    },
    Switch {
        key: "LARP_FRAME_OVERLAP",
        label: "Processor and card at once",
        about: "Lets the game send the next frame while the card still draws the last one. Real frames, about one frame more delay.",
        choices: ON_OFF,
        unset: "0",
        live: false,
    },
    Switch {
        // As `crate::copywait::SWITCH`.
        key: "LARP_COPY_WAIT_ON_CPU",
        label: "Copy waits on the processor",
        about: "While the card is busy, the processor waits for uploads so the card doesn't. A test: compare fps.",
        choices: ON_OFF,
        unset: "0",
        live: false,
    },
    Switch {
        // `crate::host` `PreludeUploads`: the same copies, recorded on the graphics queue in the
        // submission's own call instead of on the copy queue the submission then waits for.
        key: "LARP_PRELUDE_UPLOADS",
        label: "Uploads in the frame's lists",
        about: "Small updates go with the frame's own work, not on a second queue the card waits for. Same picture. Test it.",
        choices: ON_OFF,
        unset: "0",
        live: false,
    },
    Switch {
        key: "LARP_THIN_STREAM_YIELD",
        label: "Calmer streaming",
        about: "Smoother when driving fast, for a few percent less fps.",
        choices: ON_OFF,
        unset: "0",
        live: false,
    },
];

/// A file of `key = value` lines: those that are one of ours, with a value the menu has.
pub fn parse(text: &str) -> BTreeMap<String, String> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(k, v)| (k.trim(), v.trim()))
        .filter(|(k, v)| SWITCHES.iter().any(|s| s.key == *k && s.choices.iter().any(|c| c.0 == *v)))
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect()
}

/// The picks in `dir`, empty without a file.
pub fn read(dir: &Path) -> BTreeMap<String, String> {
    std::fs::read_to_string(dir.join(FILE)).map(|text| parse(&text)).unwrap_or_default()
}

fn text_of(picks: &BTreeMap<String, String>) -> String {
    let mut text = String::from(
        "; Made by F10 > Vannum. These win over vannum.ini and stay after an update.\n\
         ; Delete this file to go back to what Vannum recommends.\n",
    );
    for (k, v) in picks {
        text.push_str(&format!("{k} = {v}\n"));
    }
    text
}

struct Store {
    path: Option<PathBuf>,
    picks: BTreeMap<String, String>,
    /// By switch: what the run goes by now, and what it began with.
    running: Vec<String>,
    began: Vec<String>,
}

fn store() -> MutexGuard<'static, Store> {
    static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
    STORE
        .get_or_init(|| {
            let dir = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_owned));
            let running: Vec<String> = SWITCHES
                .iter()
                .map(|s| {
                    let var = if s.key == STREAM_BUDGET { STREAM_BUDGET_IS } else { s.key };
                    let value = std::env::var(var).ok().map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
                    // "1" of the draw distance is 30 frames a second, as it was written before.
                    match value.as_deref() {
                        Some("1") if s.key == "LARP_AUTO_DETAIL" => "30".to_owned(),
                        _ => value.unwrap_or_else(|| s.unset.to_owned()),
                    }
                })
                .collect();
            Mutex::new(Store {
                picks: dir.as_deref().map(read).unwrap_or_default(),
                path: dir.map(|d| d.join(FILE)),
                began: running.clone(),
                running,
            })
        })
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// How a switch stands.
pub struct Standing {
    /// What the menu shows: the pick, else what the run goes by.
    pub text: String,
    /// The place of that among the choices, if it is one.
    pub at: Option<usize>,
    /// Picked by the player.
    pub own: bool,
    /// What the run still goes by, if the pick waits for a restart.
    pub still: Option<String>,
}

fn text_for(switch: &Switch, value: &str) -> String {
    match switch.choices.iter().find(|c| c.0 == value) {
        Some(c) => c.1.to_owned(),
        None if value.is_empty() => "automatic".to_owned(),
        None => value.to_owned(),
    }
}

pub fn standing(i: usize) -> Standing {
    let store = store();
    let (switch, running) = (&SWITCHES[i], &store.running[i]);
    let pick = store.picks.get(switch.key);
    let value = pick.unwrap_or(running);
    Standing {
        text: text_for(switch, value),
        at: switch.choices.iter().position(|c| c.0 == value),
        own: pick.is_some(),
        still: (value != running).then(|| text_for(switch, running)),
    }
}

/// The player picks choice `to` of switch `i`: kept in the file, and whether the run is to
/// go by it from now on (the caller of a [`Switch::live`] one then says so to its owner).
pub fn pick(i: usize, to: usize) -> std::io::Result<bool> {
    let mut store = store();
    let (switch, value) = (&SWITCHES[i], SWITCHES[i].choices[to].0);
    let mut picks = store.picks.clone();
    picks.insert(switch.key.to_owned(), value.to_owned());
    if let Some(path) = &store.path {
        std::fs::write(path, text_of(&picks))?;
    }
    store.picks = picks;
    // The heap the card's writes go to is made at the start, or not at all.
    let live = switch.live && !(switch.key == "LARP_HEAP_DIRECT" && store.began[i] == "0")
        && !(switch.key == "LARP_HEAP_DIRECT" && crate::abtest::on());
    if live {
        store.running[i] = value.to_owned();
        match switch.key {
            "LARP_HEAP_DIRECT" => crate::abtest::set_heap_direct(value),
            "LARP_RT_SPREAD_UPDATES" => crate::rtspread::set(value == "1"),
            "LARP_LIGHT_PROGRAMS" => crate::pipeline::sorts::choose(value),
            crate::tuning::SWITCH => crate::pipeline::sorts::use_saved(value == "1"),
            _ => {}
        }
    }
    tracing::info!(switch = switch.key, value, now = live, "F10, Vannum: picked");
    Ok(live)
}

/// The sorts of light programs there are, for the light test (F12 in a measuring run).
pub fn light_sorts() -> impl ExactSizeIterator<Item = &'static str> {
    crate::pipeline::sorts::SORTS[..crate::pipeline::sorts::LIGHT_SORTS].iter().map(|s| s.0)
}

/// Has all of them made.
pub fn want_light_sorts() {
    crate::pipeline::sorts::want_all();
}

/// How many programs have sort `at`; `None` while they are being made, unless `waited`: then
/// those not made yet do not count.
pub fn light_sort_made(at: usize, waited: bool) -> Option<usize> {
    crate::pipeline::sorts::made(at, waited)
}

/// How far the making is, 0 to 1.
pub fn light_sorts_progress() -> f32 {
    crate::pipeline::sorts::light_progress()
}

/// The test's own in place of the player's pick; `None`: the pick again.
/// What is still being made, for the log.
pub fn light_sorts_still_making() -> Vec<String> {
    crate::pipeline::sorts::still_making()
}

pub fn hold_light_sort(at: Option<usize>) {
    crate::pipeline::sorts::hold(at);
}

/// The light test is over: what it wanted and is not made yet is not made.
pub fn light_test_over() {
    crate::pipeline::sorts::unwant_light();
}

/// How many builds of any program are being made now (light pick, light or program test).
pub fn builds_in_flight() -> usize {
    crate::pipeline::sorts::in_flight()
}

/// Every pick forgotten, the program test's too: the next start goes by `vannum.ini` alone.
pub fn forget() -> std::io::Result<()> {
    crate::tuning::forget()?;
    let mut store = store();
    if let Some(path) = &store.path
        && let Err(e) = std::fs::remove_file(path)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        return Err(e);
    }
    store.picks.clear();
    Ok(())
}

#[cfg(test)]
mod vannum_switch_tests {
    use super::{FILE, MASTER, SWITCHES, parse, read, text_for, text_of};

    #[test]
    fn every_switch_has_its_default_among_its_choices() {
        for (i, s) in SWITCHES.iter().enumerate() {
            assert!(s.choices.len() > 1, "{}", s.key);
            assert!(s.unset.is_empty() || s.choices.iter().any(|c| c.0 == s.unset), "{}", s.key);
            assert!(SWITCHES[..i].iter().all(|o| o.key != s.key && o.label != s.label), "{}", s.key);
            assert!(s.label.len() <= 30 && s.choices.iter().all(|c| c.1.len() <= 20), "{}", s.key);
        }
        assert_eq!(text_for(&SWITCHES[0], "1"), "on");
        assert_eq!(text_for(&SWITCHES[0], "7"), "7");
        assert_eq!(text_for(&SWITCHES[0], ""), "automatic");
        assert!(SWITCHES.iter().any(|s| s.key == crate::tuning::SWITCH && s.live));
        assert!(SWITCHES.iter().any(|s| s.key == crate::copywait::SWITCH && !s.live));
    }

    #[test]
    fn picks_come_back_as_written_and_nothing_else_does() {
        let picks = parse("\u{feff}; a note\nLARP_VANNUM = 0\nLARP_COPY_CAP_MB=6500\nLARP_COPY_CAP_MB2 = 1\nPATH = x\nLARP_HEAP_DIRECT = maybe\nstream_budget = 2800");
        assert_eq!(picks.len(), 3);
        assert_eq!(picks[MASTER], "0");
        assert_eq!(parse(&text_of(&picks)), picks);
        let dir = std::env::temp_dir().join(format!("vannum-switches-{}", std::process::id()));
        assert!(read(&dir).is_empty());
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join(FILE), text_of(&picks)).unwrap();
        assert_eq!(read(&dir), picks);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
