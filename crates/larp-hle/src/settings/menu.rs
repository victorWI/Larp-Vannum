//! The settings menu over the game: toggled with F10, driven by a pad's
//! d-pad or left stick, A and B and the shoulders, or by the keyboard's
//! arrows, Enter, Escape, Tab and the page keys (`crate::modules::gameinput`
//! gives the buttons held at each of its polls). The menu takes the input
//! while open and through release of the closing press. Other held inputs
//! can delay handoff only briefly. Drawn by `larp_gpu::overlay`.

mod fov;

use std::time::{Duration, Instant};

use larp_game::settings::{Page, Target, When};
use larp_gpu::vannum;
use larp_gpu::overlay::{self, Band, Panel, Row, Span, THUMB, TRACK, Tone, advisor};

use crate::modules::gameinput::mnk;
use crate::vehicle::AutoCenterMode;

use super::{Pick, QUEUED, State, file, save_choice, state};

/// The menu's actions, as bits of what is held.
pub const UP: u32 = 1;
pub const DOWN: u32 = 2;
pub const LEFT: u32 = 4;
pub const RIGHT: u32 = 8;
pub const CONFIRM: u32 = 0x10;
pub const BACK: u32 = 0x20;
pub const PREV_PAGE: u32 = 0x40;
pub const NEXT_PAGE: u32 = 0x80;
pub const TOGGLE: u32 = 0x100;
/// F7 switches the `first_person` option even when the menu is closed.
pub const FIRST_PERSON: u32 = 0x200;
/// Keep each host slot and the selected HID input distinct from Escape
/// until we compute navigation edges. Only the closing sources get a hold.
pub(crate) const PAD_BACK: u32 = 0x400;
pub(crate) const BACK_PADS: usize = 5;
pub(crate) const SCRIPT_BACK: u32 = PAD_BACK << BACK_PADS;
const BACK_SOURCES: u32 = BACK | SCRIPT_BACK | (((1 << BACK_PADS) - 1) * PAD_BACK);

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BackPads {
    pub held: u32,
    pub ids: [u64; BACK_PADS],
}

const DIRECTIONS: u32 = UP | DOWN | LEFT | RIGHT;
/// A direction held repeats after this, then this often.
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT_EVERY: Duration = Duration::from_millis(90);
/// Bound the wait for neutral input after closing (#1078, @oVolkra's #1118).
const SWALLOW_MAX: Duration = Duration::from_secs(2);

const COLUMNS: u16 = 76;
/// Options shown at once; the list scrolls past them.
const VISIBLE: usize = 14;
const LABEL_AT: u16 = 2;
const VALUE_AT: u16 = 34;
const WHEN_AT: u16 = 60;
/// Rows of the selected option's description.
const ABOUT_ROWS: usize = 2;

const PICTURE_PAGE: usize = 0;
const HDR_FX_PAGE: usize = 1;
const UNTESTED_PAGE: usize = 2;
const CONTROLS_PAGE: usize = 3;
/// Larp-Vannum's own changes (`larp_gpu::vannum`), one step left of the first page.
const VANNUM_PAGE: usize = 4;
const PAGE_COUNT: usize = 5;
const PAGE_NAMES: [&str; PAGE_COUNT] = ["Performance", "Picture", "Advanced", "Controls", "Vannum"];

const AIM_SENS_STEPS: &[f32] = &[
    0.0004, 0.0006, 0.0008, 0.0010, 0.0012, 0.0015, 0.0018, 0.0022, 0.0026, 0.0030, 0.0040, 0.0050,
    0.0060,
];

const STICK_SENS_STEPS: &[f32] = &[0.045, 0.075, 0.100, 0.135, 0.175, 0.220, 0.280, 0.350];

#[derive(Clone, Copy, Debug)]
enum ControlRow {
    PadSetting(usize),
    AimSensitivity,
    StickSensitivity,
    InvertY,
    SprintMode,
    KeyboardDriving,
    VehicleAutoCenter,
    NativeActions,
    WheelWeaponSwitch,
    AutoPadLayout,
    PromptStyle,
    Bind(usize),
    ResetDefaults,
}

fn control_rows(s: &State) -> Vec<ControlRow> {
    let mut rows: Vec<_> = on_page(s, CONTROLS_PAGE).into_iter().map(ControlRow::PadSetting).collect();
    rows.extend([
        ControlRow::AimSensitivity,
        ControlRow::StickSensitivity,
        ControlRow::InvertY,
        ControlRow::SprintMode,
        ControlRow::KeyboardDriving,
        ControlRow::VehicleAutoCenter,
        ControlRow::NativeActions,
        ControlRow::WheelWeaponSwitch,
        ControlRow::AutoPadLayout,
        ControlRow::PromptStyle,
    ]);
    for i in 0..mnk::CONTROLS.len() {
        rows.push(ControlRow::Bind(i));
    }
    rows.push(ControlRow::ResetDefaults);
    rows
}

#[cfg(test)]
pub(crate) fn first_binding_row() -> usize {
    let s = state();
    control_rows(s.as_ref().unwrap()).iter().position(|r| matches!(r, ControlRow::Bind(0))).unwrap()
}

fn nearest_idx(steps: &[f32], cur: f32) -> usize {
    steps
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (*a - cur).abs().total_cmp(&(*b - cur).abs()))
        .map_or(0, |(i, _)| i)
}

#[derive(Debug)]
struct Rebind {
    control_idx: usize,
    /// Wait for the Enter/A press that started rebinding to be released first.
    wait_release: bool,
    /// A key already down when capture starts is not the player's next press.
    ignored: Vec<u8>,
}

impl Rebind {
    fn next_key(&mut self, raw_vks: &[u8]) -> Option<u8> {
        self.ignored.retain(|key| raw_vks.contains(key));
        let mut fresh = raw_vks.iter().copied().filter(|vk| *vk != 0 && !self.ignored.contains(vk));
        fresh.clone().find(|&vk| !matches!(vk, 0x10..=0x12 | 0xA0..=0xA5)).or_else(|| fresh.next())
    }
}

struct CloseHold {
    /// Only closing buttons held continuously since close can outlast the deadline.
    sources: u32,
    deadline: Instant,
}

#[derive(Default)]
pub(super) struct Menu {
    open: bool,
    page: usize,
    /// Per page: the option the cursor is on and the first one shown.
    cursor: [usize; PAGE_COUNT],
    top: [usize; PAGE_COUNT],
    /// While a value is being chosen: its index in the option's picks
    /// (0 the default on settings pages).
    edit: Option<usize>,
    /// Present only while the FOV row is visible on HDR & FX.
    slider: Option<fov::Slider>,
    /// While listening for a key or Mouse1..Mouse5 click to rebind.
    rebind: Option<Rebind>,
    /// What was held at the last poll.
    held: u32,
    back_ids: [u64; BACK_PADS],
    /// The direction repeating and when it repeats next.
    repeat: Option<(u32, Instant)>,
    swallow: Option<CloseHold>,
    /// A line for the next panel (status / feedback note).
    note: Option<String>,
    /// The advisor's generation the `Limiter:` row was drawn at
    /// (`larp_gpu::overlay::advisor::generation`).
    limiter_seen: u64,
}

/// Larp-Vannum: rows that do nothing on this PC are left out of F10 (the file keeps them):
/// what only NVIDIA's cards have, and the HDR levels while the picture is not HDR.
fn idle_here(key: &str, nvidia: bool, hdr: bool) -> bool {
    match key {
        "upscaler_sharpener" | "ray_reconstruction" | "neural_rendering" | "neural_rendering_scale" | "reflex"
        | "frame_warp" | "frame_warp_reach" => !nvidia,
        "hdr_peak_brightness" | "hdr_black_level" | "hdr_brightness" | "hdr_paper_white" => !hdr,
        _ => false,
    }
}

/// [`idle_here`] of the card and picture there are. The tests look at every row.
fn shown_here(key: &str) -> bool {
    cfg!(test) || !idle_here(key, larp_gpu::nvidia_extras(), larp_gpu::hdr::hdr_active())
}

/// Split `[picture]` only in F10. New settings stay on Picture unless routed here.
fn picture_page(key: &str) -> usize {
    match key {
        "hdr" | "hdr_peak_brightness" | "hdr_black_level" | "hdr_brightness" | "hdr_paper_white"
        | "gamma" | "first_person" | "first_person_fov" | "depth_of_field" | "vignette"
        | "aim_vignette" | "dark_edges" | "heat_haze" | "motion_blur" | "motion_blur_limit"
        | "motion_blur_scale" | "scaling_mode" | "taa" | "sync_interval" | "rain_fix"
        | "panel_scale" | "perf_alerts" => HDR_FX_PAGE,
        "left_stick_sensitivity" | "left_stick_curve" | "right_stick_sensitivity" | "right_stick_curve" => CONTROLS_PAGE,
        _ => PICTURE_PAGE,
    }
}

/// Visible option indices in the settings table's order.
fn on_page(s: &State, page: usize) -> Vec<usize> {
    (0..s.opts.len())
        .filter(|&i| {
            let def = s.opts[i].def;
            if def.at_launch() || def.ini_only() || !shown_here(def.key) {
                return false;
            }
            match def.page {
                Page::Picture => picture_page(def.key) == page,
                Page::Untested => page == UNTESTED_PAGE,
            }
        })
        .collect()
}

fn index(pick: Pick) -> usize {
    pick.map_or(0, |i| i + 1)
}

fn pick(index: usize) -> Pick {
    index.checked_sub(1)
}

/// Hide Native when the active profile, output or backend cannot use it.
/// Recheck on confirmation too, in case the backend changed while editing.
fn hidden(def: &larp_game::settings::Setting, index: usize) -> bool {
    matches!(def.target, Target::UpscalerScale)
        && pick(index).is_some_and(|i| def.choices[i].value == 1.0)
        && !larp_gpu::dlss::native_available()
}

/// The next choice from `from` by `step` (1 or `n - 1`) of `n`, past those
/// the menu leaves out.
fn step_choice(def: &larp_game::settings::Setting, from: usize, step: usize, n: usize) -> usize {
    let mut at = from;
    for _ in 0..n {
        at = (at + step) % n;
        if !hidden(def, at) {
            break;
        }
    }
    at
}

/// The menu's share of a poll of the input (without raw keyboard keys).
pub fn input(held: u32, anything: bool) -> bool {
    input_with_keys(held, anything, &[])
}

/// The menu's share of a poll of the input: `held` actions, `anything` pressed,
/// and `raw_vks` (currently held keyboard virtual keys for live key rebinding).
/// Returns true if the title is to get no input from this poll.
pub fn input_with_keys(held: u32, anything: bool, raw_vks: &[u8]) -> bool {
    input_with_pad_ids(held, anything, raw_vks, [0; BACK_PADS]).0
}

/// Return full capture and the individual closing presses still hidden
/// from gameplay together, using the same poll and connection identities.
pub(crate) fn input_with_pad_ids(held: u32, anything: bool, raw_vks: &[u8], ids: [u64; BACK_PADS]) -> (bool, u32) {
    let mut guard = state();
    let Some(s) = guard.as_mut() else {
        return (false, 0);
    };
    let taken = poll_with_pad_ids(s, held, anything, raw_vks, ids);
    (taken, s.menu.swallow.as_ref().map_or(0, |hold| hold.sources))
}

fn poll_with_pad_ids(s: &mut State, held: u32, anything: bool, raw_vks: &[u8], ids: [u64; BACK_PADS]) -> bool {
    // Retire a replaced connection permanently, even if it returns during grace.
    // Leave the navigation mask alone so uninterrupted B is still one Back edge.
    if let Some(hold) = &mut s.menu.swallow {
        for (slot, (&old, &new)) in s.menu.back_ids.iter().zip(&ids).enumerate() {
            if old != new {
                hold.sources &= !(PAD_BACK << slot);
            }
        }
    }
    s.menu.back_ids = ids;
    poll(s, held, anything, raw_vks)
}

fn poll(s: &mut State, held: u32, anything: bool, raw_vks: &[u8]) -> bool {
    // Switching between Escape and B without releasing both is still one
    // Back action, but a different button must not prolong the closing press.
    let escape_pressed = held & BACK != 0 && s.menu.held & BACK == 0;
    let mut pressed = held & !s.menu.held & !BACK_SOURCES;
    if held & BACK_SOURCES != 0 && s.menu.held & BACK_SOURCES == 0 {
        pressed |= BACK;
    }
    s.menu.held = held;

    // F10 is reserved even while waiting for Enter/A to go up or capturing
    // a new binding. Neither a stuck key nor a simultaneous click can trap it.
    if pressed & TOGGLE != 0 {
        if s.menu.open {
            close_with(s, TOGGLE);
        } else {
            s.menu.open = true;
            s.menu.swallow = None;
            show(s);
        }
        return true;
    }

    // While listening for a rebind, capture the next keyboard key or Mouse1..Mouse5 click.
    if s.menu.open
        && let Some(rb) = &mut s.menu.rebind
    {
        // A fresh Escape cancels even on the exact poll that releases
        // Enter/A. Otherwise it becomes an ignored key and a later click
        // or keystroke can silently save a binding.
        if rb.wait_release && !escape_pressed {
            mnk::set_capturing_rebind(false);
            let _ = mnk::take_rebind_mouse_vk();
            if held & CONFIRM == 0 {
                rb.wait_release = false;
                rb.ignored.extend_from_slice(raw_vks);
                mnk::set_capturing_rebind(true);
            }
            return true;
        }
        let mouse = mnk::take_rebind_mouse_vk();
        let key_vk = if escape_pressed { Some(0x1b) } else { mouse.or_else(|| rb.next_key(raw_vks)) };
        if let Some(vk) = key_vk {
            mnk::set_capturing_rebind(false);
            let meta = mnk::CONTROLS[rb.control_idx];
            // The next poll uses rising edges against this poll's held mask.
            // The captured key cannot navigate or repeat until pressed again.
            s.menu.rebind = None;
            s.menu.repeat = None;
            if vk == 0x1B /* Esc */ {
                s.menu.note = Some("Rebind cancelled.".to_owned());
            } else if vk == 0x2E /* Delete */ {
                s.menu.note = Some(match mnk::set_binding(meta.key, None) {
                    Ok(path) => format!(
                        "Cleared {} (saved {}).",
                        meta.label,
                        path.file_name().and_then(|n| n.to_str()).unwrap_or("bindings.ini")
                    ),
                    Err(e) => format!("Cleared {}, could not save ({e}).", meta.label),
                });
            } else {
                let name = mnk::vk_name(vk);
                s.menu.note = Some(match mnk::set_binding(meta.key, Some(vk)) {
                    Ok(path) => format!(
                        "Bound {} -> {name} ({}).",
                        meta.label,
                        path.file_name().and_then(|n| n.to_str()).unwrap_or("bindings.ini")
                    ),
                    Err(e) => format!("Could not bind {} -> {name} ({e}).", meta.label),
                });
            }
            show(s);
        }
        return true;
    }

    if pressed & FIRST_PERSON != 0
        && let Some(o) = s.opts.iter().position(|o| o.def.target == Target::FirstPerson)
    {
        change(s, o, Some(usize::from(!crate::firstperson::on())));
        if s.menu.open {
            show(s);
        }
    }
    if !s.menu.open {
        if let Some(hold) = &mut s.menu.swallow {
            hold.sources &= held;
            if anything && Instant::now() < hold.deadline {
                return true;
            }
            // The grace period is bounded even if Escape, F10 or a single
            // pad's B never comes up. GameInput filters just those sources.
            if hold.sources == 0 {
                s.menu.swallow = None;
            }
        }
        return false;
    }
    let now = Instant::now();
    let mut act = pressed;
    match s.menu.repeat {
        _ if pressed & DIRECTIONS != 0 => {
            let d = pressed & DIRECTIONS;
            s.menu.repeat = Some((d & d.wrapping_neg(), now + REPEAT_AFTER));
        }
        Some((d, _)) if held & d == 0 => s.menu.repeat = None,
        Some((d, at)) if now >= at => {
            act |= d;
            s.menu.repeat = Some((d, now + REPEAT_EVERY));
        }
        _ => {}
    }
    if act != 0 {
        act_on(s, act);
        if s.menu.open {
            show(s);
        }
    } else if fov::mouse(s) || s.menu.limiter_seen != advisor::generation() {
        // The `Limiter:` row follows the advisor's samples (twice a
        // second at most, only when its text changed).
        show(s);
    }
    true
}

fn close(s: &mut State) {
    close_with(s, BACK_SOURCES);
}

fn close_with(s: &mut State, sources: u32) {
    fov::cancel(s);
    s.menu.slider = None;
    mnk::set_capturing_rebind(false);
    s.menu.open = false;
    s.menu.edit = None;
    s.menu.rebind = None;
    s.menu.repeat = None;
    s.menu.note = None;
    s.menu.swallow = Some(CloseHold {
        sources: s.menu.held & sources,
        deadline: Instant::now() + SWALLOW_MAX,
    });
    overlay::hide();
}

fn control_choice_count(row: ControlRow) -> usize {
    match row {
        ControlRow::AimSensitivity => AIM_SENS_STEPS.len(),
        ControlRow::StickSensitivity => STICK_SENS_STEPS.len(),
        ControlRow::InvertY
        | ControlRow::KeyboardDriving
        | ControlRow::NativeActions
        | ControlRow::AutoPadLayout
        | ControlRow::WheelWeaponSwitch => 2,
        ControlRow::SprintMode => mnk::SprintMode::ALL.len(),
        ControlRow::VehicleAutoCenter => 3,
        ControlRow::PromptStyle => mnk::PromptMode::ALL.len(),
        ControlRow::PadSetting(_) | ControlRow::Bind(_) | ControlRow::ResetDefaults => 0,
    }
}

fn control_current_idx(row: ControlRow) -> usize {
    match row {
        ControlRow::AimSensitivity => nearest_idx(AIM_SENS_STEPS, mnk::aim_sensitivity()),
        ControlRow::StickSensitivity => nearest_idx(STICK_SENS_STEPS, mnk::stick_sensitivity()),
        ControlRow::InvertY => usize::from(mnk::invert_y()),
        ControlRow::SprintMode => mnk::SprintMode::ALL
            .iter()
            .position(|&m| m == mnk::sprint_mode())
            .unwrap_or(0),
        ControlRow::KeyboardDriving => usize::from(mnk::keyboard_driving_setting()),
        ControlRow::VehicleAutoCenter => match mnk::vehicle_auto_center_mode() {
            AutoCenterMode::Off => 0,
            AutoCenterMode::Auto => 1,
            AutoCenterMode::On => 2,
        },
        ControlRow::NativeActions => usize::from(mnk::native_actions_enabled()),
        ControlRow::WheelWeaponSwitch => usize::from(mnk::wheel_weapon_switch_enabled()),
        ControlRow::AutoPadLayout => usize::from(mnk::auto_pad_layout_enabled()),
        ControlRow::PromptStyle => mnk::PromptMode::ALL
            .iter()
            .position(|&m| m == mnk::prompt_mode())
            .unwrap_or(0),
        ControlRow::PadSetting(_) | ControlRow::Bind(_) | ControlRow::ResetDefaults => 0,
    }
}

fn control_choice_text(row: ControlRow, idx: usize) -> String {
    match row {
        ControlRow::AimSensitivity => {
            format!("{:.4}", AIM_SENS_STEPS[idx.min(AIM_SENS_STEPS.len() - 1)])
        }
        ControlRow::StickSensitivity => {
            format!("{:.3}", STICK_SENS_STEPS[idx.min(STICK_SENS_STEPS.len() - 1)])
        }
        ControlRow::InvertY
        | ControlRow::KeyboardDriving
        | ControlRow::NativeActions
        | ControlRow::AutoPadLayout
        | ControlRow::WheelWeaponSwitch => {
            if idx != 0 { "on" } else { "off" }.to_owned()
        }
        ControlRow::SprintMode => mnk::SprintMode::ALL
            .get(idx)
            .copied()
            .unwrap_or_default()
            .as_str()
            .to_owned(),
        ControlRow::VehicleAutoCenter => match idx {
            0 => "off",
            1 => "auto (1.5s)",
            _ => "on",
        }
        .to_owned(),
        ControlRow::PromptStyle => mnk::PromptMode::ALL
            .get(idx)
            .copied()
            .unwrap_or_default()
            .as_str()
            .to_owned(),
        ControlRow::PadSetting(_) | ControlRow::Bind(_) | ControlRow::ResetDefaults => String::new(),
    }
}

fn apply_control_choice(s: &mut State, row: ControlRow, idx: usize) {
    let file_label = |p: &std::path::Path| {
        p.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("bindings.ini")
            .to_owned()
    };
    let res = match row {
        ControlRow::AimSensitivity => {
            let v = AIM_SENS_STEPS[idx.min(AIM_SENS_STEPS.len() - 1)];
            mnk::set_aim_sensitivity(v).map(|p| format!("AimSensitivity -> {v:.4} ({})", file_label(&p)))
        }
        ControlRow::StickSensitivity => {
            let v = STICK_SENS_STEPS[idx.min(STICK_SENS_STEPS.len() - 1)];
            mnk::set_stick_sensitivity(v).map(|p| format!("Sensitivity -> {v:.3} ({})", file_label(&p)))
        }
        ControlRow::InvertY => {
            let on = idx != 0;
            mnk::set_invert_y(on).map(|p| {
                format!("InvertY -> {} ({})", if on { "on" } else { "off" }, file_label(&p))
            })
        }
        ControlRow::SprintMode => {
            let mode = mnk::SprintMode::ALL.get(idx).copied().unwrap_or_default();
            mnk::set_sprint_mode(mode)
                .map(|p| format!("SprintMode -> {} ({})", mode.as_str(), file_label(&p)))
        }
        ControlRow::KeyboardDriving => {
            let on = idx != 0;
            mnk::set_keyboard_driving(on).map(|p| {
                format!("KeyboardDriving -> {} ({})", if on { "on" } else { "off" }, file_label(&p))
            })
        }
        ControlRow::VehicleAutoCenter => {
            let mode = match idx {
                0 => AutoCenterMode::Off,
                1 => AutoCenterMode::Auto,
                _ => AutoCenterMode::On,
            };
            mnk::set_vehicle_auto_center_mode(mode)
                .map(|p| format!("VehicleAutoCenter -> {} ({})", mode.as_str(), file_label(&p)))
        }
        ControlRow::NativeActions => {
            let on = idx != 0;
            mnk::set_native_actions_enabled(on).map(|p| {
                format!("NativeActions -> {} ({})", if on { "on" } else { "off" }, file_label(&p))
            })
        }
        ControlRow::WheelWeaponSwitch => {
            let on = idx != 0;
            mnk::set_wheel_weapon_switch_enabled(on).map(|p| {
                format!(
                    "WheelWeaponSwitch -> {} ({})",
                    if on { "on" } else { "off" },
                    file_label(&p)
                )
            })
        }
        ControlRow::AutoPadLayout => {
            let on = idx != 0;
            mnk::set_auto_pad_layout(on).map(|p| {
                format!("AutoPadLayout -> {} ({})", if on { "on" } else { "off" }, file_label(&p))
            })
        }
        ControlRow::PromptStyle => {
            let mode = mnk::PromptMode::ALL.get(idx).copied().unwrap_or_default();
            mnk::set_prompt_mode(mode).map(|p| {
                format!("Prompts -> {} (next start, {})", mode.as_str(), file_label(&p))
            })
        }
        ControlRow::PadSetting(_) | ControlRow::Bind(_) | ControlRow::ResetDefaults => return,
    };
    s.menu.note = Some(match res {
        Ok(msg) => msg,
        Err(e) => format!("Could not save bindings.ini ({e})."),
    });
}

fn edit_setting(s: &mut State, o: usize, e: usize, act: u32) {
    let def = s.opts[o].def;
    if def.target == Target::FirstPersonFov {
        fov::adjust(s, o, e, act);
        return;
    }
    let n = def.choices.len() + 1;
    if act & (UP | LEFT) != 0 {
        s.menu.edit = Some(step_choice(def, e, n - 1, n));
    } else if act & (DOWN | RIGHT) != 0 {
        s.menu.edit = Some(step_choice(def, e, 1, n));
    } else if act & CONFIRM != 0 {
        s.menu.edit = None;
        if !hidden(def, e) {
            change(s, o, pick(e));
        }
    } else if act & BACK != 0 {
        s.menu.edit = None;
    }
}

/// The choice a value moves to by one step left or right of where it stands, stopping at the
/// ends: from its own value, or from the choice the default is.
fn neighbour(opt: &super::Opt, right: bool) -> Option<usize> {
    let def = opt.def;
    let default = || {
        let same = |text: &str| def.choices.iter().position(|c| c.text.eq_ignore_ascii_case(text));
        def.target.layer_default().and_then(same).or_else(|| {
            let v = opt.title?;
            def.choices.iter().position(|c| (c.value - v).abs() < 1e-4)
        })
    };
    let Some(mut at) = opt.wanted.or_else(default) else {
        // Nothing is known of the default: from before the first or behind the last.
        return (if right { 0..def.choices.len() } else { 0..0 }).find(|&i| !hidden(def, i + 1));
    };
    loop {
        at = if right { at + 1 } else { at.checked_sub(1)? };
        if at >= def.choices.len() {
            return None;
        }
        if !hidden(def, at + 1) {
            return Some(at);
        }
    }
}

/// Left or right on a setting: what takes effect at once is changed at once. What makes the
/// title stop for a moment, or waits for the next start, is only shown until A or Enter.
fn step_setting(s: &mut State, o: usize, act: u32) {
    if let Some(var) = s.opts[o].def.env.filter(|_| s.opts[o].env.is_some()) {
        s.menu.note = Some(format!("Set by {var}, not changed here."));
        return;
    }
    if s.opts[o].def.target == Target::FirstPersonFov {
        s.menu.edit = Some(index(s.opts[o].wanted));
        fov::adjust(s, o, index(s.opts[o].wanted), act & (LEFT | RIGHT));
        return;
    }
    let Some(to) = neighbour(&s.opts[o], act & RIGHT != 0) else { return };
    if matches!(s.opts[o].when(s.live), When::Now) {
        change(s, o, Some(to));
    } else {
        s.menu.edit = Some(index(Some(to)));
    }
}

fn act_on_controls(s: &mut State, act: u32) {
    let list = control_rows(s);
    let at = s.menu.cursor[CONTROLS_PAGE].min(list.len().saturating_sub(1));
    let Some(&row) = list.get(at) else { return };
    s.menu.note = None;

    if let Some(e) = s.menu.edit {
        if let ControlRow::PadSetting(o) = row {
            edit_setting(s, o, e, act);
            return;
        }
        let n = control_choice_count(row).max(1);
        if act & (UP | LEFT) != 0 {
            s.menu.edit = Some((e + n - 1) % n);
        } else if act & (DOWN | RIGHT) != 0 {
            s.menu.edit = Some((e + 1) % n);
        } else if act & CONFIRM != 0 {
            s.menu.edit = None;
            apply_control_choice(s, row, e);
        } else if act & BACK != 0 {
            s.menu.edit = None;
        }
        return;
    }

    if act & UP != 0 {
        s.menu.cursor[CONTROLS_PAGE] = (at + list.len() - 1) % list.len();
    } else if act & DOWN != 0 {
        s.menu.cursor[CONTROLS_PAGE] = (at + 1) % list.len();
    } else if act & PREV_PAGE != 0 {
        s.menu.page = (s.menu.page + PAGE_COUNT - 1) % PAGE_COUNT;
    } else if act & NEXT_PAGE != 0 {
        s.menu.page = (s.menu.page + 1) % PAGE_COUNT;
    } else if act & (LEFT | RIGHT) != 0 {
        if let ControlRow::PadSetting(o) = row {
            step_setting(s, o, act);
        } else if let n @ 1.. = control_choice_count(row)
            && mnk::enabled()
        {
            let now = control_current_idx(row);
            let to = if act & RIGHT != 0 { (now + 1).min(n - 1) } else { now.saturating_sub(1) };
            if to != now {
                apply_control_choice(s, row, to);
            }
        }
    } else if act & CONFIRM != 0 {
        if let ControlRow::PadSetting(o) = row {
            s.menu.edit = Some(index(s.opts[o].wanted));
            return;
        }
        if !mnk::enabled() {
            s.menu.note = Some("Mouse & Keyboard inactive (check Enabled=1 or bindings.ini syntax).".to_owned());
            return;
        }
        match row {
            ControlRow::Bind(i) => {
                s.menu.rebind = Some(Rebind { control_idx: i, wait_release: true, ignored: Vec::new() });
                return;
            }
            ControlRow::ResetDefaults => {
                s.menu.note = Some(match mnk::reset_defaults() {
                    Ok(p) => format!(
                        "Reset controls to defaults ({}).",
                        p.file_name().and_then(|n| n.to_str()).unwrap_or("bindings.ini")
                    ),
                    Err(e) => format!("Could not reset bindings.ini ({e})."),
                });
            }
            _ => s.menu.edit = Some(control_current_idx(row)),
        }
    } else if act & BACK != 0 {
        close(s);
        return;
    }

    let page = s.menu.page;
    let at = s.menu.cursor[page];
    let top = &mut s.menu.top[page];
    if at < *top {
        *top = at;
    } else if at >= *top + VISIBLE {
        *top = at + 1 - VISIBLE;
    }
}

/// The switches and, last, the row that forgets the player's picks.
const VANNUM_ROWS: usize = vannum::SWITCHES.len() + 1;

/// Left and Right step through a switch's choices, A or Enter goes round them. Each pick is
/// kept in its file at once; none makes the game stop.
fn act_on_vannum(s: &mut State, act: u32) {
    let at = s.menu.cursor[VANNUM_PAGE].min(VANNUM_ROWS - 1);
    s.menu.note = None;
    if act & UP != 0 {
        s.menu.cursor[VANNUM_PAGE] = (at + VANNUM_ROWS - 1) % VANNUM_ROWS;
    } else if act & DOWN != 0 {
        s.menu.cursor[VANNUM_PAGE] = (at + 1) % VANNUM_ROWS;
    } else if act & PREV_PAGE != 0 {
        s.menu.page = VANNUM_PAGE - 1;
    } else if act & NEXT_PAGE != 0 {
        s.menu.page = (VANNUM_PAGE + 1) % PAGE_COUNT;
    } else if act & BACK != 0 {
        close(s);
    } else if act & (LEFT | RIGHT | CONFIRM) != 0 {
        let Some(switch) = vannum::SWITCHES.get(at) else {
            if act & CONFIRM != 0 {
                s.menu.note = Some(match vannum::forget() {
                    Ok(()) => "Back to what Vannum recommends after a restart.".to_owned(),
                    Err(e) => format!("Could not remove {} ({e}).", vannum::FILE),
                });
            }
            return;
        };
        let now = vannum::standing(at).at;
        let last = switch.choices.len() - 1;
        let to = match now {
            // A value of `vannum.ini` the menu has no word for.
            None => 0,
            Some(n) if act & CONFIRM != 0 => (n + 1) % (last + 1),
            Some(n) if act & RIGHT != 0 => (n + 1).min(last),
            Some(n) => n.saturating_sub(1),
        };
        if Some(to) == now {
            return;
        }
        match vannum::pick(at, to) {
            Ok(true) if switch.key == "LARP_AUTO_DETAIL" => super::autodetail::set(switch.choices[to].0),
            Ok(_) => {}
            Err(e) => s.menu.note = Some(format!("Could not save {} ({e}).", vannum::FILE)),
        }
    }
}

/// The rows on the screen with the cursor at `at`: from the first, or so many that `at` is last.
fn vannum_rows_at(at: usize) -> std::ops::Range<usize> {
    let top = (at + 1).saturating_sub(VISIBLE);
    top..top + VISIBLE
}

#[test]
fn every_row_of_the_vannum_page_can_be_seen() {
    for at in 0..VANNUM_ROWS {
        let rows = vannum_rows_at(at);
        assert!(rows.contains(&at) && rows.len() == VISIBLE, "{at}");
    }
    assert_eq!(vannum_rows_at(0).start, 0);
}

fn show_vannum(s: &State) {
    let at = s.menu.cursor[VANNUM_PAGE].min(VANNUM_ROWS - 1);
    let mut rows = vec![title_bar(VANNUM_PAGE), rule()];
    let mut status = (String::new(), Tone::Dim);
    for slot in vannum_rows_at(at) {
        let selected = slot == at;
        let tone = if selected { Tone::Heading } else { Tone::Text };
        let spans = if let Some(switch) = vannum::SWITCHES.get(slot) {
            let standing = vannum::standing(slot);
            let mut spans = vec![
                span(LABEL_AT, switch.label, tone),
                span(VALUE_AT, standing.text, value_tone(standing.own)),
            ];
            if standing.still.is_some() {
                spans.push(span(WHEN_AT, "after a restart", Tone::Later));
            }
            if selected {
                status = match standing.still {
                    Some(still) => (format!("Now still: {still}. Restart the game to use your choice."), Tone::Later),
                    None if switch.live => ("Changes at once.".to_owned(), Tone::Dim),
                    None => ("Changes after a restart of the game.".to_owned(), Tone::Dim),
                };
            }
            spans
        } else if slot == VANNUM_ROWS - 1 {
            vec![span(LABEL_AT, "Back to recommended", tone)]
        } else {
            Vec::new()
        };
        rows.push(row(if selected { Band::Selected } else { Band::Plain }, spans));
    }
    if let Some(note) = &s.menu.note {
        status = (note.clone(), Tone::Later);
    }
    let about = vannum::SWITCHES
        .get(at)
        .map_or("Forgets your choices on this page. Press A or Enter.", |switch| switch.about);
    foot(&mut rows, about, row(Band::Plain, vec![span(0, status.0, status.1)]), HINTS);
    overlay::show(Panel { columns: COLUMNS, rows });
}

fn act_on(s: &mut State, act: u32) {
    let page = s.menu.page;
    if page == CONTROLS_PAGE {
        act_on_controls(s, act);
        return;
    }
    if page == VANNUM_PAGE {
        act_on_vannum(s, act);
        return;
    }
    let list = on_page(s, page);
    let at = s.menu.cursor[page].min(list.len().saturating_sub(1));
    let Some(&o) = list.get(at) else { return };
    s.menu.note = None;
    if let Some(e) = s.menu.edit {
        edit_setting(s, o, e, act);
        return;
    }
    if act & UP != 0 {
        s.menu.cursor[page] = (at + list.len() - 1) % list.len();
    } else if act & DOWN != 0 {
        s.menu.cursor[page] = (at + 1) % list.len();
    } else if act & PREV_PAGE != 0 {
        s.menu.page = (page + PAGE_COUNT - 1) % PAGE_COUNT;
    } else if act & NEXT_PAGE != 0 {
        s.menu.page = (page + 1) % PAGE_COUNT;
    } else if act & (LEFT | RIGHT) != 0 {
        step_setting(s, o, act);
    } else if act & CONFIRM != 0 {
        match s.opts[o].def.env.filter(|_| s.opts[o].env.is_some()) {
            Some(var) => {
                s.menu.note = Some(format!(
                    "Fixed by {var} in the environment: not changed here."
                ))
            }
            None => {
                let opt = &s.opts[o];
                let current = index(opt.wanted);
                // A saved Native may have come from a different profile.
                // Open on the effective choice without overwriting the file.
                s.menu.edit = Some(if hidden(opt.def, current) {
                    index(opt.def.choices.iter().position(|c| c.text == "quality"))
                } else {
                    current
                });
            }
        }
    } else if act & BACK != 0 {
        close(s);
        return;
    }
    let page = s.menu.page;
    let at = s.menu.cursor[page];
    let top = &mut s.menu.top[page];
    if at < *top {
        *top = at;
    } else if at >= *top + VISIBLE {
        *top = at + 1 - VISIBLE;
    }
}

/// The file's value of option `o` becomes `to`: written to the file at
/// once, and given to the title at once or at the next start.
fn change(s: &mut State, o: usize, to: Pick) {
    let opt = &mut s.opts[o];
    if opt.wanted == to {
        return;
    }
    let (was, def) = (opt.text(opt.wanted), opt.def);
    let text = to.map_or("default", |i| def.choices[i].text);
    if let Err(e) = save_choice(&s.path, &mut s.file, def, text) {
        // The FOV slider previews before confirmation. All other choices
        // remain unapplied until the save succeeds, so retry stays possible.
        if def.target == Target::FirstPersonFov {
            super::ours(def.target, opt.written());
        }
        s.menu.note = Some("Could not save settings.ini. Check file access and try again.".into());
        tracing::warn!(path = %s.path.display(), %e, "settings: menu choice not saved");
        return;
    }
    opt.wanted = to;
    let saved = format!("written to {}", s.path.display());
    let when = match opt.when(s.live) {
        w @ (When::Now | When::Reset) if !def.target.in_block() => {
            opt.running = to;
            super::ours(def.target, to.map(|i| def.choices[i].value));
            if w == When::Now { "at once, by the layer" } else { "at the title's frame reset, which the layer asks for" }
                .to_owned()
        }
        w @ (When::Now | When::Reset) => {
            opt.queued = Some(to);
            QUEUED.store(true, std::sync::atomic::Ordering::Release);
            if w == When::Now { "at once" } else { "at once, by the title's frame reset" }.to_owned()
        }
        When::Start(why) => format!("at the next start ({why})"),
    };
    println!(
        "settings       menu: {} {} -> {}, {when}; {saved}",
        def.key,
        was,
        opt.text(to)
    );
}

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("one line at least");
        if !line.is_empty() && line.len() + 1 + word.len() > width {
            lines.push(word.to_owned());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

fn span(column: u16, text: impl Into<String>, tone: Tone) -> Span {
    Span { column, text: text.into(), tone }
}

fn row(band: Band, spans: Vec<Span>) -> Row {
    Row { band, spans }
}

fn rule() -> Row {
    row(Band::Rule, Vec::new())
}

fn when_text(when: When) -> (&'static str, Tone) {
    match when {
        When::Now => ("now", Tone::Now),
        When::Reset => ("now, resets", Tone::Now),
        When::Start(_) => ("next start", Tone::Later),
    }
}

fn title_bar(page: usize) -> Row {
    // The drawing sets the tabs against the right side, the open one raised.
    let mut title = vec![span(1, "Settings", Tone::Heading)];
    let mut column = COLUMNS - PAGE_NAMES.iter().map(|name| name.len() as u16 + 3).sum::<u16>();
    for (i, name) in PAGE_NAMES.iter().enumerate() {
        title.push(span(column, *name, if i == page { Tone::Value } else { Tone::Dim }));
        column += name.len() as u16 + 3;
    }
    row(Band::Title, title)
}

/// What stands at the end of a row: nothing for a change that shows at once.
fn when_word(when: &'static str) -> Option<Span> {
    match when {
        "next start" => Some(span(WHEN_AT, "after a restart", Tone::Dim)),
        "now, resets" => Some(span(WHEN_AT, "short freeze", Tone::Dim)),
        "rebind" | "now" => None,
        other => Some(span(WHEN_AT, other, Tone::Dim)),
    }
}

/// A value as it stands: one of one's own stands out from the game's or the layer's.
fn value_tone(own: bool) -> Tone {
    if own { Tone::Value } else { Tone::Dim }
}

/// A value's text in the menu's words: the title's own is the game's.
fn plain(text: String) -> String {
    match text.strip_prefix("title") {
        Some("") => "game default".to_owned(),
        Some(rest) => format!("game default{rest}"),
        None => text,
    }
}

/// A value being chosen.
fn choosing(value: &str) -> [Span; 2] {
    [span(VALUE_AT, format!("\u{2039} {value} \u{203a}"), Tone::Heading), span(WHEN_AT, "Enter to set", Tone::Value)]
}

/// Along the list's right side: how much of it shows, and where (nothing if all does).
fn scroll_mark(slot: usize, top: usize, len: usize) -> Option<Span> {
    (len > VISIBLE).then(|| {
        let (from, to) = (top * VISIBLE / len, ((top + VISIBLE) * VISIBLE).div_ceil(len));
        let sign = if (from..to).contains(&slot) { THUMB } else { TRACK };
        span(COLUMNS - 1, sign.to_string(), Tone::Dim)
    })
}

/// The panel's end: what the row under the cursor is for, how it stands, and the keys.
fn foot(rows: &mut Vec<Row>, about: &str, status: Row, hints: &str) {
    rows.push(rule());
    let mut about = wrap(about, (COLUMNS + 32) as usize);
    about.resize(ABOUT_ROWS, String::new());
    for line in about.into_iter().take(ABOUT_ROWS) {
        rows.push(row(Band::Plain, vec![span(0, line, Tone::Text)]));
    }
    rows.push(status);
    rows.push(rule());
    rows.push(row(Band::Plain, vec![span(0, hints, Tone::Dim)]));
}

const HINTS: &str = "Up/Down  move      Left/Right  change      Tab or LB/RB  next page      B or Esc  close";
const CHOOSE_HINTS: &str = "Left/Right  choose      A or Enter  set      B or Esc  cancel";

/// Where the `Limiter:` row's text starts: after its label, the text has
/// [`advisor::SUMMARY_MOST`] columns.
const LIMITER_AT: u16 = 10;

/// What limits the frame rate now (`larp_gpu::overlay::advisor`), at the foot of the
/// Performance page while the row under the cursor has nothing to say.
fn limiter_row() -> Row {
    let (text, tone) = advisor::limiter();
    row(Band::Plain, vec![span(0, "Limit now", Tone::Dim), span(LIMITER_AT, text, tone)])
}

fn control_row_view(s: &State, r: ControlRow) -> (&'static str, String, &'static str, &'static str) {
    match r {
        ControlRow::PadSetting(o) => {
            let opt = &s.opts[o];
            (opt.def.label, opt.text(opt.wanted), when_text(opt.when(s.live)).0, opt.def.about)
        }
        ControlRow::AimSensitivity => (
            "Aim sensitivity",
            format!("{:.4}", mnk::aim_sensitivity()),
            "now",
            "1:1 native mouse sensitivity (rad/count). Hotkeys: [ / ] adjust live.",
        ),
        ControlRow::StickSensitivity => (
            "Mouse stick sensitivity",
            format!("{:.3}", mnk::stick_sensitivity()),
            "now",
            "Mouse-to-right-stick speed (used on weapon wheel and Alt RightStickMouse).",
        ),
        ControlRow::InvertY => (
            "Invert Y",
            if mnk::invert_y() { "on" } else { "off" }.to_owned(),
            "now",
            "Invert vertical 1:1 mouse aiming.",
        ),
        ControlRow::SprintMode => (
            "Sprint mode",
            mnk::sprint_mode().as_str().to_owned(),
            "now",
            "Optional Auto-Sprint mode: tap (auto-tap A), holda (hold A), click/hold (LS for Standard FPS).",
        ),
        ControlRow::KeyboardDriving => (
            "Keyboard driving",
            if mnk::keyboard_driving_setting() { "on" } else { "off" }.to_owned(),
            "now",
            "W/S gas/brake or throttle, Shift/Ctrl lean or pitch, Space handbrake/boat jump, Q/E yaw, G gear. F5 toggles.",
        ),
        ControlRow::VehicleAutoCenter => (
            "Vehicle auto-center",
            match mnk::vehicle_auto_center_mode() {
                AutoCenterMode::Off => "off",
                AutoCenterMode::Auto => "auto (1.5s)",
                AutoCenterMode::On => "on",
            }
            .to_owned(),
            if crate::vehicle::auto_center_hook_active() { "now" } else { "next start" },
            "Vehicle follow camera: auto (1.5s mouse hold), off (never), or on (stock). F8 cycles live.",
        ),
        ControlRow::NativeActions => (
            "Native PC actions",
            if mnk::native_actions_enabled() { "on" } else { "off" }.to_owned(),
            "now",
            "Direct PC native controls: wheel weapon switch, H headlights, G quick-throw, X shoulder, Ctrl dive, RMB car aim.",
        ),
        ControlRow::WheelWeaponSwitch => (
            "Wheel weapon switch",
            if mnk::wheel_weapon_switch_enabled() { "on" } else { "off" }.to_owned(),
            "now",
            "Scroll wheel cycles weapons on foot and items inside Weapon Wheel (Map zoom and Menus unaffected).",
        ),
        ControlRow::AutoPadLayout => (
            "Automatic controller layout",
            if mnk::auto_pad_layout_enabled() { "on" } else { "off" }.to_owned(),
            "now",
            "Adapt on-foot keys to the controller layout. Turn off to send the buttons you mapped.",
        ),
        ControlRow::PromptStyle => (
            "Button prompts",
            mnk::prompt_mode().as_str().to_owned(),
            "next start",
            "On-screen icon style: auto (PC key caps with bindings.ini), keys, xbox, or playstation.",
        ),
        ControlRow::Bind(i) => {
            let m = mnk::CONTROLS[i];
            (m.label, mnk::format_binding(m.key), "rebind", m.about)
        }
        ControlRow::ResetDefaults => (
            "Reset Mouse & Keyboard",
            "press Enter".to_owned(),
            "now",
            "Restore all default Mouse & Keyboard settings and bindings in bindings.ini.",
        ),
    }
}

fn show_controls(s: &State) {
    let list = control_rows(s);
    let at = s.menu.cursor[CONTROLS_PAGE].min(list.len().saturating_sub(1));
    let top = s.menu.top[CONTROLS_PAGE];
    let mut rows = vec![title_bar(CONTROLS_PAGE), rule()];
    for slot in 0..VISIBLE {
        let Some(&item) = list.get(top + slot) else {
            rows.push(row(Band::Plain, Vec::new()));
            continue;
        };
        let selected = top + slot == at;
        let (label, value, when, _) = control_row_view(s, item);
        let mut spans = vec![span(LABEL_AT, label, if selected { Tone::Heading } else { Tone::Text })];
        if selected && s.menu.rebind.is_some() {
            spans.push(span(VALUE_AT, "Press a key...", Tone::Later));
        } else if let Some(e) = s.menu.edit.filter(|_| selected) {
            spans.extend(choosing(&match item {
                ControlRow::PadSetting(o) => s.opts[o].text(pick(e)),
                _ => control_choice_text(item, e),
            }));
        } else {
            let own = !matches!(item, ControlRow::PadSetting(o) if s.opts[o].wanted.is_none());
            spans.push(span(VALUE_AT, value, value_tone(own)));
            spans.extend(when_word(when));
        }
        spans.extend(scroll_mark(slot, top, list.len()));
        rows.push(row(if selected { Band::Selected } else { Band::Plain }, spans));
    }

    let about = list.get(at).map_or("", |&item| control_row_view(s, item).3);
    let pad = match list.get(at) {
        Some(&ControlRow::PadSetting(o)) => Some(&s.opts[o]),
        _ => None,
    };
    let status = s.menu.note.clone().unwrap_or_else(|| {
        if let Some(o) = pad {
            return super::ours_status(o.def);
        }
        match (mnk::bindings_path(), list.get(at)) {
            (None, _) => "Off: mouse and keyboard are disabled, or bindings.ini has a mistake.".to_owned(),
            (_, Some(&ControlRow::Bind(i))) => format!("Default: {}", mnk::CONTROLS[i].default_text),
            _ => String::new(),
        }
    });
    let max_status = (COLUMNS - 2) as usize;
    let status = if status.chars().count() > max_status {
        let tail: String = status
            .chars()
            .rev()
            .take(max_status - 3)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        format!("...{tail}")
    } else {
        status
    };
    let hints = if s.menu.rebind.is_some() {
        "Press a key or mouse button      Esc  cancel      Delete  clear"
    } else if s.menu.edit.is_some() {
        CHOOSE_HINTS
    } else if let Some(ControlRow::Bind(_)) = list.get(at) {
        "Enter  choose a new key      Tab or LB/RB  next page      B or Esc  close"
    } else {
        HINTS
    };
    foot(&mut rows, about, row(Band::Plain, vec![span(0, status, Tone::Dim)]), hints);
    overlay::show(Panel { columns: COLUMNS, rows });
}

/// The panel for the menu as it stands, shown from the next present.
fn show(s: &mut State) {
    let page = s.menu.page;
    s.menu.limiter_seen = advisor::generation();
    let mut previous = s.menu.slider.take();
    if page == CONTROLS_PAGE {
        show_controls(s);
        return;
    }
    if page == VANNUM_PAGE {
        show_vannum(s);
        return;
    }
    let list = on_page(s, page);
    let at = s.menu.cursor[page].min(list.len().saturating_sub(1));
    let top = s.menu.top[page];
    let mut rows = vec![title_bar(page), rule()];
    for slot in 0..VISIBLE {
        let Some(&o) = list.get(top + slot) else {
            rows.push(row(Band::Plain, Vec::new()));
            continue;
        };
        let opt = &s.opts[o];
        let selected = top + slot == at;
        if opt.def.target == Target::FirstPersonFov {
            let edit = s.menu.edit.filter(|_| selected);
            let mut fov = fov::row(opt, selected, edit);
            fov.spans.extend(scroll_mark(slot, top, list.len()));
            rows.push(fov);
            if selected || s.menu.edit.is_none() {
                s.menu.slider = Some(previous.take().unwrap_or_else(|| fov::Slider::new(top + slot, o)));
            }
            continue;
        }
        let label_tone = if selected { Tone::Heading } else { Tone::Text };
        let mut spans = vec![span(LABEL_AT, opt.def.label, label_tone)];
        match (&opt.env, s.menu.edit.filter(|_| selected)) {
            (Some((text, _)), _) => {
                spans.push(span(VALUE_AT, text.clone(), Tone::Fixed));
                spans.push(span(WHEN_AT, "set elsewhere", Tone::Fixed));
            }
            (None, Some(e)) => spans.extend(choosing(&plain(opt.text(pick(e))))),
            (None, None) => {
                spans.push(span(VALUE_AT, plain(opt.text(opt.wanted)), value_tone(opt.wanted.is_some())));
                spans.extend(when_word(when_text(opt.when(s.live)).0));
            }
        }
        spans.extend(scroll_mark(slot, top, list.len()));
        rows.push(row(
            if selected {
                Band::Selected
            } else {
                Band::Plain
            },
            spans,
        ));
    }
    let selected = list.get(at).map(|&o| &s.opts[o]);
    let about = selected.map_or("", |o| o.def.about);
    // One line: what just happened, what holds the option, how it stands, or else (on the
    // first page) what limits the frame rate.
    let (line, tone) = match selected {
        _ if s.menu.note.is_some() => (s.menu.note.clone().unwrap_or_default(), Tone::Later),
        Some(o) if s.manager.is_none() && o.def.target.in_block() => {
            ("This game version has no hooks for it: nothing changes.".to_owned(), Tone::Fixed)
        }
        Some(o) => match (&o.env, o.def.env) {
            (Some((text, _)), Some(var)) => (format!("Set by {var}={text}. The file's value is not used."), Tone::Fixed),
            _ => {
                let when = o.when(s.live);
                let waits = matches!(when, When::Start(_));
                if waits && o.wanted != o.running {
                    (format!("Now still {}. {}", o.text(o.running), file::when(when)), Tone::Later)
                } else if waits {
                    (file::when(when), Tone::Dim)
                } else {
                    (super::ours_status(o.def), Tone::Dim)
                }
            }
        },
        None => (String::new(), Tone::Dim),
    };
    let status = if !line.is_empty() {
        row(Band::Plain, vec![span(0, line, tone)])
    } else if page == PICTURE_PAGE {
        limiter_row()
    } else {
        row(Band::Plain, Vec::new())
    };
    let hints = if s.menu.edit.is_some() && selected.is_some_and(|o| o.def.target == Target::FirstPersonFov) {
        "Left/Right  adjust      Down  reset      A or Enter  save      B or Esc  cancel"
    } else if s.menu.edit.is_some() {
        CHOOSE_HINTS
    } else {
        HINTS
    };
    foot(&mut rows, about, status, hints);
    overlay::show(Panel { columns: COLUMNS, rows });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open_menu() -> State {
        State {
            path: Default::default(),
            file: file::File::parse(""),
            opts: Vec::new(),
            menu: Menu { open: true, ..Menu::default() },
            manager: None,
            live: false,
            applied: false,
        }
    }

    fn menu_with_options() -> State {
        let mut s = open_menu();
        s.opts = crate::settings::options(&s.path, &s.file);
        s
    }

    #[test]
    fn picture_hdr_fx_and_controls_partition_the_visible_picture_settings() {
        let s = menu_with_options();
        let keys = |page| {
            on_page(&s, page).into_iter().map(|i| s.opts[i].def.key).collect::<Vec<_>>()
        };
        let visible = |page| {
            larp_game::settings::SETTINGS.iter()
                .filter(|def| def.page == page && !def.at_launch() && !def.ini_only())
                .map(|def| def.key)
                .collect::<Vec<_>>()
        };
        let picture = keys(PICTURE_PAGE);
        let fx = keys(HDR_FX_PAGE);
        let controls = keys(CONTROLS_PAGE);
        let mut actual = [picture.as_slice(), fx.as_slice(), controls.as_slice()].concat();
        let mut expected = visible(Page::Picture);
        actual.sort_unstable();
        expected.sort_unstable();
        assert_eq!(actual, expected);
        assert!(actual.windows(2).all(|pair| pair[0] != pair[1]));
        assert_eq!(keys(UNTESTED_PAGE), visible(Page::Untested));
        assert_eq!(controls, [
            "left_stick_sensitivity", "left_stick_curve", "right_stick_sensitivity", "right_stick_curve",
        ]);

        assert!(picture.starts_with(&["display_mode", "frame_rate", "upscaler", "upscaler_mode"]));
        assert!(!picture.iter().any(|key| key.starts_with("hdr")));
        for key in ["ray_reconstruction", "frame_generation", "reflex"] {
            assert!(picture[..VISIBLE].contains(&key), "{key}");
        }
        assert!(fx.starts_with(&[
            "hdr", "hdr_peak_brightness", "hdr_black_level", "hdr_brightness", "hdr_paper_white",
        ]));
        for key in [
            "gamma", "first_person", "first_person_fov", "depth_of_field", "vignette",
            "aim_vignette", "dark_edges", "heat_haze", "motion_blur", "motion_blur_limit",
            "motion_blur_scale", "scaling_mode", "taa", "sync_interval", "rain_fix",
            "panel_scale", "perf_alerts",
        ] {
            assert!(fx.contains(&key), "{key}");
        }
        assert_eq!(picture_page("future_picture_option"), PICTURE_PAGE);
    }

    #[test]
    fn title_tabs_fit_with_room_between_spans_on_every_page() {
        let names = PAGE_NAMES;
        for page in 0..names.len() {
            let title = title_bar(page);
            assert_eq!(title.spans.len(), names.len() + 1);
            assert_eq!(title.spans[0].text, "Settings");
            let mut end = 0;
            for span in &title.spans {
                assert!(span.column > end, "{span:?}");
                end = span.column + span.text.chars().count() as u16;
                assert!(end < COLUMNS, "{span:?}");
            }
            for (i, name) in names.iter().enumerate() {
                let tab = &title.spans[i + 1];
                assert_eq!(tab.text, *name);
                assert_eq!(tab.tone, if i == page { Tone::Value } else { Tone::Dim });
            }
        }
    }

    #[test]
    fn page_keys_wrap_and_preserve_scroll_positions() {
        let mut s = menu_with_options();
        assert_eq!(s.menu.page, 0);
        for page in 0..4 {
            assert_eq!(s.menu.page, page);
            assert_eq!((s.menu.cursor[page], s.menu.top[page]), (0, 0));
            act_on(&mut s, UP);
            assert!(s.menu.top[page] > 0);
            act_on(&mut s, NEXT_PAGE);
        }
        assert_eq!(s.menu.page, VANNUM_PAGE);
        act_on(&mut s, UP);
        assert_eq!(s.menu.cursor[VANNUM_PAGE], VANNUM_ROWS - 1);
        assert!(VANNUM_ROWS <= VISIBLE, "the page does not scroll");
        show_vannum(&s);
        act_on(&mut s, NEXT_PAGE);
        assert_eq!(s.menu.page, 0);
        let positions = (s.menu.cursor, s.menu.top);
        for (action, order) in [
            (PREV_PAGE, [4, 3, 2, 1, 0]),
            (NEXT_PAGE, [1, 2, 3, 4, 0]),
        ] {
            for page in order {
                act_on(&mut s, action);
                assert_eq!(s.menu.page, page);
                assert_eq!((s.menu.cursor, s.menu.top), positions);
            }
        }
    }

    #[test]
    fn fov_slider_activates_only_on_hdr_fx_while_its_row_is_visible() {
        let mut s = menu_with_options();
        show(&mut s);
        assert!(s.menu.slider.is_none());
        act_on(&mut s, NEXT_PAGE);
        show(&mut s);
        assert_eq!(s.menu.page, HDR_FX_PAGE);
        assert!(s.menu.slider.is_some());
        let row = on_page(&s, HDR_FX_PAGE)
            .iter()
            .position(|&i| s.opts[i].def.target == Target::FirstPersonFov)
            .unwrap();
        // Wrapping to the last row scrolls the slider out of mouse reach.
        act_on(&mut s, UP);
        show(&mut s);
        assert!(s.menu.top[HDR_FX_PAGE] > row);
        assert!(s.menu.slider.is_none());
        act_on(&mut s, DOWN);
        for _ in 0..row {
            act_on(&mut s, DOWN);
        }
        act_on(&mut s, CONFIRM);
        show(&mut s);
        assert!(s.menu.slider.is_some() && s.menu.edit.is_some());
        act_on(&mut s, CONFIRM);
        act_on(&mut s, NEXT_PAGE);
        show(&mut s);
        assert!(s.menu.slider.is_none());
        act_on(&mut s, PREV_PAGE);
        show(&mut s);
        assert_eq!(s.menu.cursor[HDR_FX_PAGE], row);
        assert!(s.menu.slider.is_some());
        overlay::hide();
    }

    #[test]
    fn controller_rows_save_cancel_and_reset_without_mouse_or_keyboard() {
        // Keep live stick settings, bindings and the overlay private to this test.
        const CHILD: &str = "LARP_TEST_PAD_MENU";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                .env(CHILD, "1")
                .env("LARP_MNK", "0")
                .output().unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(output.status.success() && stdout.contains("1 passed;"), "{stdout}{}", String::from_utf8_lossy(&output.stderr));
            return;
        }
        assert!(!mnk::enabled());
        let mut s = menu_with_options();
        s.menu.page = CONTROLS_PAGE;
        let path = std::env::temp_dir().join(format!("larp-pad-menu-{}.ini", std::process::id()));
        let text = "[picture]\n; keep\nperf_alerts = auto\n";
        std::fs::write(&path, text).unwrap();
        s.file = file::File::parse(text);
        let rows = control_rows(&s);
        let options = on_page(&s, CONTROLS_PAGE);
        assert_eq!(options.len(), 4);
        for (at, o) in options.into_iter().enumerate() {
            assert!(matches!(rows[at], ControlRow::PadSetting(i) if i == o));
            assert_eq!(s.menu.cursor[CONTROLS_PAGE], at);
            assert!(super::super::ours_status(s.opts[o].def).contains("inactive"));
            let (_, value, when, _) = control_row_view(&s, rows[at]);
            assert_eq!(value, s.opts[o].text(None));
            assert_eq!(when, "now");
            act_on(&mut s, CONFIRM);
            assert_eq!(s.menu.edit, Some(0));
            act_on(&mut s, LEFT);
            let last = s.opts[o].def.choices.len();
            assert_eq!(s.menu.edit, Some(last));
            show(&mut s);
            act_on(&mut s, BACK);
            assert!(s.menu.open && s.menu.edit.is_none());
            let before = s.file.text();
            // A file cannot be its own parent directory. Saving must fail.
            s.path = path.join("settings.ini");
            for action in [CONFIRM, LEFT, CONFIRM] {
                act_on(&mut s, action);
            }
            assert!(s.menu.note.as_deref().unwrap().contains("Could not save"));
            assert_eq!((s.opts[o].wanted, s.opts[o].running), (None, None));
            assert_eq!(s.file.text(), before);
            s.path = path.clone();
            for (direction, expected) in [(LEFT, Some(last - 1)), (RIGHT, None)] {
                for action in [CONFIRM, direction, CONFIRM] {
                    act_on(&mut s, action);
                }
                assert_eq!((s.opts[o].wanted, s.opts[o].running), (expected, expected));
                assert!(s.opts[o].queued.is_none());
                let saved = std::fs::read_to_string(&path).unwrap();
                assert!(saved.contains("; keep") && saved.contains("perf_alerts = auto"));
                assert_eq!(crate::settings::options(&path, &file::File::parse(&saved))[o].wanted, expected);
            }
            act_on(&mut s, DOWN);
        }
        act_on(&mut s, CONFIRM);
        assert!(s.menu.note.as_deref().unwrap().contains("Mouse & Keyboard inactive"));
        let first = rows.iter().position(|row| matches!(row, ControlRow::Bind(0))).unwrap();
        while s.menu.cursor[CONTROLS_PAGE] < first {
            act_on(&mut s, DOWN);
        }
        assert_eq!(s.menu.top[CONTROLS_PAGE] + VISIBLE, first + 1);
        show(&mut s);
        assert!(matches!(rows.last(), Some(ControlRow::ResetDefaults)));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn automatic_pad_layout_is_one_switch_outside_the_action_list() {
        let rows = control_rows(&menu_with_options());
        assert_eq!(rows.iter().filter(|r| matches!(r, ControlRow::AutoPadLayout)).count(), 1);
        assert_eq!(control_choice_count(ControlRow::AutoPadLayout), 2);
        assert_eq!(control_choice_text(ControlRow::AutoPadLayout, 0), "off");
        assert_eq!(control_choice_text(ControlRow::AutoPadLayout, 1), "on");
        assert!(!mnk::CONTROLS.iter().any(|m| m.key == "AutoPadLayout"));
    }

    #[test]
    fn close_returns_gameplay_at_the_deadline_and_tracks_only_the_original_press() {
        for (action, keys) in [(TOGGLE, &[0x79][..]), (BACK, &[0x1b][..]), (PAD_BACK, &[][..])] {
            let mut s = open_menu();
            // Controls accepts Back without a settings file or picture rows.
            s.menu.page = CONTROLS_PAGE;
            assert!(poll(&mut s, action, true, keys));
            assert!(!s.menu.open);
            assert!(poll(&mut s, action, true, keys));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            let mut moving = keys.to_vec();
            moving.push(b'W');
            assert!(!poll(&mut s, action | UP, true, &moving));
            assert_eq!(s.menu.swallow.as_ref().unwrap().sources, action);
            assert!(!poll(&mut s, UP, true, b"W"));
            assert!(s.menu.swallow.is_none());
            assert!(!poll(&mut s, 0, false, &[]));
            assert!(!poll(&mut s, BACK, true, &[0x1b]));
        }
    }

    #[test]
    fn closing_back_follows_only_continuous_visible_connections() {
        use crate::modules::gameinput::back_sample;
        let sample = |reports: &[(u64, bool)]| back_sample(true, Some((1, true)), true, reports);
        let hid = sample(&[(8, true)]);
        let replaced = sample(&[(7, true), (8, false)]);
        let disconnected = sample(&[(7, true)]);
        let overlap = back_sample(false, Some((1, true)), false, &[(8, true)]);
        let host = back_sample(false, Some((1, true)), false, &[]);
        let script = back_sample(false, None, true, &[]);
        let script_on_idle_pad = back_sample(false, Some((1, false)), true, &[]);
        assert_eq!(script_on_idle_pad.held, SCRIPT_BACK);
        let both = back_sample(false, Some((1, true)), true, &[]);
        assert_eq!(hid.held, PAD_BACK << 4);
        assert_eq!(sample(&[(7, false), (8, true)]).held, 0);
        assert_eq!(both.held, PAD_BACK | SCRIPT_BACK);
        assert_eq!(overlap.held, PAD_BACK | (PAD_BACK << 4));
        let read = |s: &mut State, b: BackPads| poll_with_pad_ids(s, b.held, b.held != 0, &[], b.ids);
        for (first, next, last, taken) in [
            (hid, hid, hid, true),
            (hid, replaced, replaced, false),
            (hid, replaced, hid, false),
            (hid, disconnected, disconnected, false),
            (overlap, host, host, true),
            (overlap, hid, hid, true),
            (host, both, script, false),
            (script, both, host, false),
            (script_on_idle_pad, both, host, false),
            (both, script, script, true),
            (host, host, back_sample(false, Some((2, true)), false, &[]), false),
            (both, hid, hid, false),
        ] {
            let mut s = open_menu();
            s.menu.page = CONTROLS_PAGE;
            assert!(read(&mut s, first));
            assert!(!s.menu.open);
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now() + Duration::from_secs(3600);
            assert!(read(&mut s, next));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!read(&mut s, last));
            assert_eq!(s.menu.swallow.is_some(), taken, "{first:?} -> {next:?} -> {last:?}");
        }
    }

    fn poll_back(s: &mut State, sources: u32) -> bool {
        let keys: &[u8] = if sources & BACK != 0 { &[0x1b] } else { &[] };
        poll(s, sources, sources != 0, keys)
    }

    #[test]
    fn back_handoff_without_a_neutral_poll_keeps_only_the_grace_period() {
        for (first, second) in [(BACK, PAD_BACK), (PAD_BACK, BACK), (PAD_BACK, PAD_BACK << 1)] {
            let mut s = open_menu();
            s.menu.page = CONTROLS_PAGE;
            assert!(poll_back(&mut s, first));
            assert!(!s.menu.open);
            assert!(poll_back(&mut s, second));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!poll_back(&mut s, second));
            assert!(s.menu.swallow.is_none());
        }
    }

    #[test]
    fn back_handoff_during_overlap_waits_only_for_continuous_closing_presses() {
        for (first, second) in [(BACK, PAD_BACK), (PAD_BACK, BACK), (PAD_BACK << 4, PAD_BACK << 1)] {
            let mut s = open_menu();
            s.menu.page = CONTROLS_PAGE;
            assert!(poll_back(&mut s, first));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!poll_back(&mut s, first | second));
            assert_eq!(s.menu.swallow.as_ref().unwrap().sources, first);
            assert!(!poll_back(&mut s, second));
            assert!(s.menu.swallow.is_none());

            // Both closed together. Once released, the first button cannot
            // take over again when the second is finally released.
            let mut s = open_menu();
            s.menu.page = CONTROLS_PAGE;
            assert!(poll_back(&mut s, first | second));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!poll_back(&mut s, second));
            assert!(!poll_back(&mut s, first | second));
            assert_eq!(s.menu.swallow.as_ref().unwrap().sources, second);
            assert!(!poll_back(&mut s, first));
            assert!(s.menu.swallow.is_none());
        }
    }

    #[test]
    fn back_handoff_does_not_turn_edit_cancel_into_a_second_navigation_press() {
        let mut s = open_menu();
        // Redraw an in-memory settings row without loading live bindings.
        s.opts = crate::settings::options(&s.path, &s.file);
        s.opts.retain(|o| o.def.key == "reflection_quality");
        s.menu.page = UNTESTED_PAGE;
        s.menu.edit = Some(0);
        assert!(poll_back(&mut s, PAD_BACK));
        assert!(s.menu.open && s.menu.edit.is_none());
        let mut ids = [0; BACK_PADS];
        ids[0] = 7;
        assert!(poll_with_pad_ids(&mut s, PAD_BACK, true, &[], ids));
        assert!(s.menu.open);
        assert!(poll_back(&mut s, PAD_BACK | BACK));
        assert!(poll_back(&mut s, BACK));
        assert!(s.menu.open);
        assert!(poll_back(&mut s, 0));
        assert!(poll_back(&mut s, BACK));
        assert!(!s.menu.open);
    }

    #[test]
    fn a_neutral_poll_releases_immediately_but_drift_and_unrelated_holds_are_bounded() {
        let mut s = open_menu();
        assert!(poll(&mut s, TOGGLE, true, &[0x79]));
        assert!(!poll(&mut s, 0, false, &[]));
        assert!(!poll(&mut s, 0, true, b"W"));

        // A trigger or mild drift contributes only to "anything". Larger
        // left-stick drift also contributes a menu direction.
        for (held, keys) in [(0, &[][..]), (UP, &[][..]), (0, &b"W"[..]), (BACK, &[0x1b][..])] {
            let mut s = open_menu();
            assert!(poll(&mut s, TOGGLE | held, true, &[0x79]));
            assert!(poll(&mut s, held, true, keys));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!poll(&mut s, held, true, keys));
            assert!(s.menu.swallow.is_none());
            assert!(!poll(&mut s, held, true, keys));
        }
    }

    #[test]
    fn reopening_cancels_the_previous_hold_and_a_new_back_press_is_not_the_old_one() {
        let mut s = open_menu();
        assert!(poll(&mut s, TOGGLE, true, &[0x79]));
        assert!(poll(&mut s, 0, true, &[]));
        assert!(poll(&mut s, TOGGLE, true, &[0x79]));
        assert!(s.menu.open && s.menu.swallow.is_none());
        assert!(poll(&mut s, 0, false, &[]));
        s.menu.page = CONTROLS_PAGE;
        assert!(poll(&mut s, PAD_BACK, true, &[]));
        assert!(poll(&mut s, 0, true, &[]));
        s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
        assert!(!poll(&mut s, PAD_BACK, true, &[]));
    }

    #[test]
    fn escape_cancels_even_when_confirm_releases_in_the_same_poll() {
        for confirm in [0, CONFIRM] {
            let mut s = open_menu();
            s.menu.rebind = Some(Rebind { control_idx: 0, wait_release: true, ignored: Vec::new() });
            assert!(poll(&mut s, CONFIRM, true, &[0x0d]));
            assert!(poll(&mut s, confirm | BACK, true, &[0x1b]));
            assert!(s.menu.open && s.menu.rebind.is_none());
            assert_eq!(s.menu.note.as_deref(), Some("Rebind cancelled."));
            assert!(poll(&mut s, BACK, true, &[0x1b, b'K']));
            assert!(s.menu.open && s.menu.rebind.is_none());
        }
    }

    #[test]
    fn escape_beats_a_fresh_key_and_click_on_release_or_during_rebind() {
        use windows_sys::Win32::UI::WindowsAndMessaging::WM_LBUTTONDOWN;

        // The bindings store and mouse queue are process-wide. An empty file
        // loads built-in defaults. Block the atomic writer even on regression.
        const CHILD: &str = "LARP_TEST_REBIND_ESCAPE";
        let Some(root) = std::env::var_os(CHILD) else {
            let root = std::env::temp_dir().join(format!("larp-rebind-{}", std::process::id()));
            std::fs::create_dir(&root).unwrap();
            let path = root.join("bindings.ini");
            std::fs::File::create_new(&path).unwrap();
            let blocker = path.with_extension("ini.new");
            std::fs::create_dir(&blocker).unwrap();
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                .env(CHILD, &root)
                .env("LARP_MNK", "1")
                .env("LARP_MNK_BINDINGS", &path)
                .env("LARP_DATA_DIR", &path)
                .output();
            std::fs::remove_dir(blocker).unwrap();
            std::fs::remove_file(path).unwrap();
            std::fs::remove_dir(root).unwrap();
            let output = output.unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success() && stdout.contains("1 passed;"),
                "{stdout}{}",
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        };
        let root = std::path::PathBuf::from(root);
        let path = root.join("bindings.ini");
        assert_eq!(root.parent(), Some(std::env::temp_dir().as_path()));
        assert_eq!(std::env::var_os("LARP_MNK_BINDINGS").as_deref(), Some(path.as_os_str()));
        assert!(path.is_file() && path.with_extension("ini.new").is_dir());
        assert_eq!(mnk::bindings_path(), Some(path));

        for (capturing, click) in [(false, false), (true, false), (true, true)] {
            let mut s = open_menu();
            s.menu.page = CONTROLS_PAGE;
            s.menu.cursor[CONTROLS_PAGE] = control_rows(&s)
                .iter()
                .position(|r| matches!(r, ControlRow::Bind(0)))
                .unwrap();
            assert!(poll(&mut s, CONFIRM, true, &[0x0d, b'W']));
            assert!(s.menu.rebind.as_ref().unwrap().wait_release);
            if capturing {
                assert!(poll(&mut s, 0, true, b"W"));
                assert!(!s.menu.rebind.as_ref().unwrap().wait_release);
            }
            if click {
                assert_eq!(mnk::window_message(std::ptr::null_mut(), WM_LBUTTONDOWN, 0, 0), Some(0));
            }
            // K precedes Escape so ordinary first-key selection would try to save.
            assert!(poll(&mut s, BACK, true, &[b'W', b'K', 0x1b]));
            assert!(s.menu.open && s.menu.rebind.is_none());
            // A save attempt, including a failed one, reports a different note.
            assert_eq!(s.menu.note.as_deref(), Some("Rebind cancelled."));
            assert_eq!(mnk::take_rebind_mouse_vk(), None);
            assert!(poll(&mut s, BACK, true, &[b'W', b'K', 0x1b]));
            assert!(s.menu.open);

            // Start another edit without releasing W or K. Neither key nor
            // the cancelled click may complete it, even after both keys lift.
            assert!(poll(&mut s, CONFIRM, true, &[0x0d, b'W', b'K']));
            assert!(poll(&mut s, 0, true, b"WK"));
            assert!(poll(&mut s, 0, true, b"WK"));
            assert!(poll(&mut s, 0, false, &[]));
            let rb = s.menu.rebind.as_mut().unwrap();
            assert!(!rb.wait_release);
            assert_eq!(rb.next_key(b"K"), Some(b'K'));
            assert!(poll(&mut s, BACK, true, &[0x1b]));
            assert_eq!(s.menu.note.as_deref(), Some("Rebind cancelled."));
        }
    }

    #[test]
    fn rebind_ignores_preexisting_keys_and_f10_can_always_close() {
        let mut s = open_menu();
        s.menu.rebind = Some(Rebind { control_idx: 0, wait_release: true, ignored: Vec::new() });
        assert!(poll(&mut s, CONFIRM, true, &[0x0d, b'W']));
        assert!(poll(&mut s, 0, true, b"W"));
        let rb = s.menu.rebind.as_mut().unwrap();
        assert!(!rb.wait_release);
        assert_eq!(rb.next_key(b"W"), None);
        assert_eq!(rb.next_key(&[b'W', 0x10, b'K']), Some(b'K'));
        assert_eq!(rb.next_key(&[]), None);
        assert_eq!(rb.next_key(b"W"), Some(b'W'));
        // Escape cancels the rebind. A held Escape must not close the menu too.
        assert!(poll(&mut s, BACK, true, &[0x1b]));
        assert!(s.menu.open && s.menu.rebind.is_none());
        assert!(poll(&mut s, BACK, true, &[0x1b]));
        assert!(s.menu.open);
        assert!(poll(&mut s, BACK | TOGGLE, true, &[0x1b, 0x79]));
        assert!(!s.menu.open);
        for wait_release in [false, true] {
            let mut s = open_menu();
            s.menu.rebind = Some(Rebind { control_idx: 0, wait_release, ignored: Vec::new() });
            assert!(poll(&mut s, CONFIRM | TOGGLE, true, &[0x0d, 0x79]));
            assert!(!s.menu.open && s.menu.rebind.is_none());
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!poll(&mut s, TOGGLE, true, &[0x79]));
            assert_eq!(s.menu.swallow.as_ref().unwrap().sources, TOGGLE);
            assert!(!poll(&mut s, CONFIRM, true, &[0x0d]));
        }
    }

    #[test]
    fn reflection_quality_waits_for_restart_in_both_directions() {
        use crate::settings::{BLOCK_SIZE, applying, load};
        use std::sync::atomic::Ordering;

        // load and applying touch process-wide settings shared with other tests.
        const CHILD: &str = "LARP_TEST_REFLECTION_RESTART";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                .env(CHILD, "1")
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success() && stdout.contains("1 passed;"),
                "{stdout}{}",
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }

        let root = std::env::temp_dir().join(format!("larp-reflections-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("settings.ini");
        std::fs::write(&path, "[untested]\nreflection_quality = default\n").unwrap();
        let apply = |title: i32| {
            let mut block = [0u8; BLOCK_SIZE];
            block[0x4c4..0x4c8].copy_from_slice(&title.to_le_bytes());
            // SAFETY: this test owns a complete, writable settings block.
            unsafe { applying(block.as_mut_ptr()) };
            i32::from_le_bytes(block[0x4c4..0x4c8].try_into().unwrap())
        };
        load(path.clone());
        assert_eq!(apply(0), 0);
        for (actions, saved, title, current, next) in [
            (&[LEFT][..], "ultra", 0, 0, 3),
            (&[RIGHT, RIGHT][..], "low", 1, 3, 0),
            (&[LEFT][..], "default", 1, 0, 1),
        ] {
            {
                let mut guard = state();
                let s = guard.as_mut().unwrap();
                s.live = true;
                s.menu.page = UNTESTED_PAGE;
                let rows = on_page(s, UNTESTED_PAGE);
                let row = rows.iter()
                    .position(|&i| s.opts[i].def.key == "reflection_quality")
                    .unwrap();
                s.menu.cursor[UNTESTED_PAGE] = row;
                act_on(s, CONFIRM);
                for &action in actions {
                    act_on(s, action);
                }
                act_on(s, CONFIRM);
                let opt = &s.opts[rows[row]];
                assert_eq!(when_text(opt.when(s.live)).0, "next start");
                assert_ne!(opt.wanted, opt.running);
                assert_eq!(opt.queued, None);
                assert!(!QUEUED.load(Ordering::Acquire));
            }
            assert_eq!(apply(title), current);
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                format!("[untested]\nreflection_quality = {saved}\n")
            );
            load(path.clone());
            assert_eq!(apply(1), next);
        }

        let mut guard = state();
        let s = guard.as_mut().unwrap();
        s.live = true;
        for (key, when) in [("mirror_quality", When::Reset), ("particle_quality", When::Now)] {
            let i = s.opts.iter().position(|o| o.def.key == key).unwrap();
            assert_eq!(s.opts[i].when(s.live), when);
            change(s, i, Some(1));
            assert_eq!(s.opts[i].queued, Some(Some(1)));
            assert!(QUEUED.swap(false, Ordering::AcqRel));
        }
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn left_and_right_step_from_the_value_there_is_and_stop_at_the_ends() {
        let mut s = menu_with_options();
        let at = |s: &State, key: &str| s.opts.iter().position(|o| o.def.key == key).unwrap();
        let text = |s: &State, o: usize, i: Option<usize>| i.map(|i| s.opts[o].def.choices[i].text);
        // From the layer's default, not from the first choice.
        let o = at(&s, "draw_scale");
        assert_eq!(text(&s, o, neighbour(&s.opts[o], false)), Some("90%"));
        s.opts[o].wanted = Some(0);
        assert_eq!(neighbour(&s.opts[o], false), None);
        assert_eq!(neighbour(&s.opts[o], true), Some(1));
        s.opts[o].wanted = Some(s.opts[o].def.choices.len() - 1);
        assert_eq!(neighbour(&s.opts[o], true), None);
        // From the title's own value, once it is known.
        let o = at(&s, "global_illumination_quality");
        assert_eq!(text(&s, o, neighbour(&s.opts[o], true)), Some("low"));
        assert_eq!(neighbour(&s.opts[o], false), None);
        s.opts[o].title = Some(1.0);
        assert_eq!(text(&s, o, neighbour(&s.opts[o], true)), Some("high"));
        assert_eq!(text(&s, o, neighbour(&s.opts[o], false)), Some("low"));
        // What is not taken at once is only shown: nothing is written before A or Enter.
        s.live = true;
        step_setting(&mut s, o, RIGHT);
        assert_eq!((s.menu.edit, s.opts[o].wanted), (Some(3), None));
    }

    #[test]
    fn rows_that_do_nothing_on_this_pc_are_left_out() {
        for key in ["reflex", "frame_warp", "ray_reconstruction", "upscaler_sharpener"] {
            assert!(idle_here(key, false, true) && !idle_here(key, true, false), "{key}");
        }
        assert!(idle_here("hdr_black_level", true, false) && !idle_here("hdr_black_level", false, true));
        for key in ["hdr", "upscaler", "frame_generation", "upscaler_sharpening"] {
            assert!(!idle_here(key, false, false), "{key}");
        }
    }

    #[test]
    fn the_scroll_mark_covers_the_rows_in_view() {
        assert!((0..VISIBLE).all(|slot| scroll_mark(slot, 0, VISIBLE).is_none()));
        for len in [VISIBLE + 1, 40, 83] {
            for top in 0..=len - VISIBLE {
                let thumb: Vec<_> = (0..VISIBLE)
                    .filter(|&i| scroll_mark(i, top, len).unwrap().text.starts_with(THUMB))
                    .collect();
                assert!(!thumb.is_empty());
                assert_eq!(thumb[0] == 0, top * VISIBLE < len);
                assert_eq!(*thumb.last().unwrap() == VISIBLE - 1, (top + VISIBLE) * VISIBLE > len * (VISIBLE - 1));
            }
        }
    }

    #[test]
    fn the_limiter_row_fits_and_follows_the_advisor() {
        let r = limiter_row();
        assert_eq!(r.band, Band::Plain);
        assert_eq!(r.spans[0].text, "Limit now");
        assert!(r.spans[0].text.len() < usize::from(LIMITER_AT));
        assert_eq!(r.spans[1].column, LIMITER_AT);
        // Every summary the advisor makes fits the menu's width.
        assert!(usize::from(LIMITER_AT) + advisor::SUMMARY_MOST <= usize::from(COLUMNS));
        assert!(r.spans[1].text.chars().count() <= advisor::SUMMARY_MOST);
        // Drawing records the advisor's generation, so the menu redraws
        // only when the summary moves.
        let mut s = open_menu();
        s.menu.limiter_seen = u64::MAX;
        show(&mut s);
        assert_ne!(s.menu.limiter_seen, u64::MAX);
        s.menu.page = CONTROLS_PAGE;
        s.menu.limiter_seen = u64::MAX;
        show(&mut s);
        assert_ne!(s.menu.limiter_seen, u64::MAX);
        overlay::hide();
    }

    #[test]
    fn upscaler_mode_default_fits_and_resets_without_baking_in_the_profile() {
        use crate::console::{self, Console};
        // The profile and frame-reset hooks are process-wide.
        const CHILD: &str = "LARP_TEST_F10_UPSCALER";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                .env(CHILD, "1")
                .output().unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(output.status.success() && stdout.contains("1 passed;"), "{stdout}{}", String::from_utf8_lossy(&output.stderr));
            return;
        }
        let mut s = open_menu();
        s.path = std::env::temp_dir().join(format!("larp-upscaler-menu-{}.ini", std::process::id()));
        let contents = "[picture]\nupscaler = off\nupscaler_mode = performance\n";
        std::fs::write(&s.path, contents).unwrap();
        s.file = file::File::parse(contents);
        s.opts = crate::settings::options(&s.path, &s.file);
        let i = s.opts.iter().position(|o| o.def.target == Target::UpscalerScale).unwrap();
        s.opts[i].env = None;
        let def = s.opts[i].def;
        assert!(on_page(&s, PICTURE_PAGE).contains(&i));
        assert!(wrap(def.about, (COLUMNS - 2) as usize).len() <= ABOUT_ROWS);
        assert!(def.label.len() < usize::from(VALUE_AT - LABEL_AT));
        for (profile, label) in [
            (Console::SeriesX, "default (performance)"),
            (Console::SeriesS, "default (quality)"),
            (Console::SeriesX, "default (performance)"),
        ] {
            console::set(profile);
            assert_eq!(s.opts[i].text(None), label);
            assert!(format!("< {label} >").len() < usize::from(WHEN_AT - VALUE_AT));
            assert_eq!(s.opts[i].text(s.opts[i].wanted), "performance");
        }
        console::set(Console::SeriesS);
        let mut request = 0_u8;
        larp_gpu::dlss::reset_hooked(&raw mut request as usize);
        larp_gpu::dlss::render_thread_hooked();
        assert_eq!(s.opts[i].when(s.live), When::Reset);
        let performance = s.opts[i].wanted;
        for choice in [None, performance, None] {
            change(&mut s, i, choice);
            assert_eq!(s.opts[i].running, choice);
            assert_eq!(s.opts[i].text(choice), if choice.is_some() { "performance" } else { "default (quality)" });
            let saved = std::fs::read_to_string(&s.path).unwrap();
            assert!(saved.contains("upscaler = off"));
            assert_eq!(crate::settings::options(&s.path, &file::File::parse(&saved))[i].running, choice);
        }
        std::fs::remove_file(s.path).unwrap();
    }

    #[test]
    fn rain_fix_changes_live_and_reset_restores_the_launcher_default() {
        let mut s = open_menu();
        s.path = std::env::temp_dir().join(format!("larp-rain-menu-{}.ini", std::process::id()));
        let contents = "[picture]\nrain_fix = default\n; keep\n";
        std::fs::write(&s.path, contents).unwrap();
        s.file = file::File::parse(contents);
        s.opts = crate::settings::options(&s.path, &s.file);
        let i = s.opts.iter().position(|o| o.def.target == Target::RainFix).unwrap();
        assert!(on_page(&s, HDR_FX_PAGE).contains(&i));
        assert_eq!(s.opts[i].when(false), When::Now);
        assert_eq!(s.opts[i].written(), None);
        for (pick, expected) in [(Some(1), Some(true)), (Some(0), Some(false)), (None, None)] {
            change(&mut s, i, pick);
            assert_eq!(crate::settings::rain_fix(), expected);
            let saved = std::fs::read_to_string(&s.path).unwrap();
            assert!(saved.contains("; keep"));
            let reread = crate::settings::options(&s.path, &file::File::parse(&saved));
            assert_eq!(reread[i].running, pick);
        }
        std::fs::remove_file(s.path).unwrap();
    }

    #[test]
    fn neural_rendering_round_trips_launcher_and_f10_choices() {
        use crate::settings::options;
        use larp_gpu::dlss::nr;

        let mut s = open_menu();
        s.path = std::env::temp_dir().join(format!("larp-nr-menu-{}.ini", std::process::id()));
        let launcher = "[picture]\nneural_rendering = off\nneural_rendering_scale = 75%\n; keep\n";
        std::fs::write(&s.path, launcher).unwrap();
        s.file = file::File::parse(launcher);
        s.opts = options(&s.path, &s.file);
        let find = |target| s.opts.iter().position(|o| o.def.target == target).unwrap();
        let on = find(Target::NeuralRendering);
        let scale = find(Target::NeuralRenderingScale);
        for index in [on, scale] {
            let opt = &s.opts[index];
            assert!(on_page(&s, PICTURE_PAGE).contains(&index));
            assert!(wrap(opt.def.about, (COLUMNS - 2) as usize).len() <= ABOUT_ROWS);
            assert!(opt.def.label.chars().count() < usize::from(VALUE_AT - LABEL_AT));
            assert_eq!(opt.when(false), When::Now);
            crate::settings::ours(opt.def.target, opt.written());
        }
        assert!(!nr::asked());
        assert_eq!(nr::scale(), 0.75);
        change(&mut s, on, Some(1));
        change(&mut s, scale, Some(2));
        assert!(nr::asked());
        assert_eq!(nr::scale(), 0.5);
        assert!(nr::status().chars().count() <= usize::from(COLUMNS - 2));
        let saved = std::fs::read_to_string(&s.path).unwrap();
        assert!(saved.contains("; keep"));
        let reread = options(&s.path, &file::File::parse(&saved));
        assert_eq!(reread[on].written(), Some(1.0));
        assert_eq!(reread[scale].written(), Some(0.5));
        change(&mut s, on, None);
        change(&mut s, scale, None);
        assert!(!nr::asked());
        assert_eq!(nr::scale(), 1.0);
        std::fs::remove_file(s.path).unwrap();
    }

    /// The screen effects' help texts carry their warnings: each is shown whole in the
    /// panel's rows for it, and each label fits before the value's column.
    #[test]
    fn the_screen_effects_help_fits_the_panel() {
        for key in ["depth_of_field", "vignette", "aim_vignette", "dark_edges", "heat_haze"] {
            let def = larp_game::settings::SETTINGS.iter().find(|s| s.key == key).expect(key);
            let about = wrap(def.about, (COLUMNS - 2) as usize);
            assert!(about.len() <= ABOUT_ROWS, "{key}: {about:?}");
            assert!(def.about.starts_with("Experimental"), "{key}");
            assert!(def.label.chars().count() < usize::from(VALUE_AT - LABEL_AT), "{key}");
        }
    }
}
