//! What the samples of [`super`] say, as the report's lines: plain data in, text out, so
//! it is tested without a process to sample.

use std::collections::HashMap;

/// Where one thread was when it was looked at, and the processor cycles it used since it
/// was last looked at (the sample's weight).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sample {
    pub rip: u64,
    pub cycles: u64,
    /// The thread's kind, an index into the kinds' names.
    pub kind: u16,
    /// `rip` just after a `syscall` instruction: the thread was in the system (waiting, or
    /// in the kernel's own work) when it was looked at; the cycles were used before that.
    pub in_call: bool,
}

/// A module of the process: where it is mapped and its file name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Module {
    pub base: u64,
    pub size: u64,
    pub name: String,
}

/// The block an address of a module falls in: `rva` rounded down to `block` bytes (a power of
/// two).
pub(crate) fn block_of(rva: u64, block: u64) -> u64 {
    rva & !(block - 1)
}

/// The module `rip` is in, from modules sorted by base.
pub(crate) fn module_of(modules: &[Module], rip: u64) -> Option<usize> {
    let i = modules.partition_point(|m| m.base <= rip).checked_sub(1)?;
    (rip - modules[i].base < modules[i].size).then_some(i)
}

/// Sorts modules by base, as [`module_of`] wants them.
pub(crate) fn sort_modules(modules: &mut [Module]) {
    modules.sort_by_key(|m| m.base);
}

/// The display drivers' own code (AMD's, NVIDIA's, Intel's user-mode drivers and compilers).
pub(crate) fn is_driver(name: &str) -> bool {
    const DRIVERS: [&str; 12] = [
        "amdxc", "amdxx", "amdxn", "atidx", "amdihk", "amdenc", "nvwgf", "nvgpucomp", "nvldumd", "igd12", "igc64", "igdgmm",
    ];
    let name = name.to_ascii_lowercase();
    DRIVERS.iter().any(|d| name.starts_with(d))
}

/// The title's own images: the loader maps each as `larp-image-<hash>.dll`.
pub(crate) fn is_title(name: &str) -> bool {
    name.to_ascii_lowercase().starts_with("larp-image-")
}

/// A sample outside every module (generated stubs, freed code).
const NO_MODULE: &str = "(unmapped)";

/// Where a sample's weight is counted: a module (or none), and whether at a system call.
type Place = (Option<usize>, bool);

/// The bytes of a block in the lines for people, and in the line per kind the script reads
/// (16: functions start 16-byte aligned, so a block is never in two of them).
pub(crate) const BLOCK: u64 = 64;
pub(crate) const FINE_BLOCK: u64 = 16;

/// What the report says besides the samples.
pub(crate) struct Context<'a> {
    pub kinds: &'a [String],
    pub modules: &'a [Module],
    /// Our own executable's index in `modules`.
    pub own: Option<usize>,
    pub wall_s: f64,
    pub threads: usize,
    /// Samples not kept: the buffer was full.
    pub dropped: u64,
    /// Processor time the sampler spent and the time it held other threads stopped, in
    /// seconds over `wall_s`.
    pub busy_s: f64,
    pub held_s: f64,
}

fn pct(part: f64, all: f64) -> f64 {
    if all > 0.0 { 100.0 * part / all } else { 0.0 }
}

fn mega(cycles: f64) -> f64 {
    cycles / 1e6
}

/// Sorts by weight, heaviest first, then by key so that equal weights come out the same way.
fn heaviest<K: Ord + Clone>(map: &HashMap<K, f64>) -> Vec<(K, f64)> {
    let mut all: Vec<(K, f64)> = map.iter().map(|(k, w)| (k.clone(), *w)).collect();
    all.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    all
}

/// The report's lines for one interval's samples.
pub(crate) fn lines(samples: &[Sample], cx: &Context) -> Vec<String> {
    let module_name = |m: Option<usize>| m.map_or(NO_MODULE, |i| cx.modules[i].name.as_str());
    // No spaces: the lines for the script are split at them.
    let place_name = |(m, in_call): Place| {
        format!("{}{}", module_name(m).replace(' ', "_"), if in_call { "[syscall]" } else { "" })
    };
    let kind_name = |k: u16| cx.kinds.get(usize::from(k)).map_or("?", String::as_str);
    let all = samples.iter().fold(0.0, |all, s| all + s.cycles as f64);
    // Per kind: its weight, by module, and our executable's blocks (both sizes).
    let mut by_kind: HashMap<u16, f64> = HashMap::new();
    let mut by_kind_module: HashMap<u16, HashMap<Place, f64>> = HashMap::new();
    // Per (module, block): weight and per kind.
    let mut blocks: HashMap<(Option<usize>, u64), (f64, HashMap<u16, f64>)> = HashMap::new();
    let mut by_place: HashMap<Place, f64> = HashMap::new();
    let mut by_module: HashMap<Option<usize>, f64> = HashMap::new();
    for s in samples {
        let w = s.cycles as f64;
        let m = module_of(cx.modules, s.rip);
        *by_kind.entry(s.kind).or_default() += w;
        *by_kind_module.entry(s.kind).or_default().entry((m, s.in_call)).or_default() += w;
        *by_place.entry((m, s.in_call)).or_default() += w;
        *by_module.entry(m).or_default() += w;
        if let Some(i) = m {
            let rva = s.rip - cx.modules[i].base;
            let block = blocks.entry((m, block_of(rva, BLOCK))).or_default();
            block.0 += w;
            *block.1.entry(s.kind).or_default() += w;
        }
    }
    let mut out = Vec::new();
    let kinds = heaviest(&by_kind);
    let shares = kinds
        .iter()
        .filter(|(_, w)| pct(*w, all) >= 0.5)
        .map(|(k, w)| {
            let modules = heaviest(&by_kind_module[k])
                .into_iter()
                .filter(|(_, mw)| pct(*mw, *w) >= 1.0)
                .take(8)
                .map(|(m, mw)| format!("{} {:.0}%", place_name(m), pct(mw, *w)))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{} {:.1}%: {modules}", kind_name(*k), pct(*w, all))
        })
        .collect::<Vec<_>>()
        .join("; ");
    let modules = heaviest(&by_place)
        .into_iter()
        .take(12)
        .map(|(m, w)| format!("{} {:.1}%", place_name(m), pct(w, all)))
        .collect::<Vec<_>>()
        .join(", ");
    out.push(format!(
        "cpu samples (LARP_CPU_SAMPLES) over {:.1} s: {} samples of {} threads, {:.0} Mcycles{}; the sampler used {:.3} cores and held \
         threads stopped {:.2} ms a second; by module: {modules}; by thread kind (share of all) and its modules (share of the kind): \
         {shares}",
        cx.wall_s,
        samples.len(),
        cx.threads,
        mega(all),
        if cx.dropped > 0 { format!(" ({} more not kept: buffer full)", cx.dropped) } else { String::new() },
        cx.busy_s / cx.wall_s.max(1e-9),
        1e3 * cx.held_s / cx.wall_s.max(1e-9),
    ));
    // The same with the samples in a system call left out and the rest rescaled: what the
    // kind's code does while it runs.
    let busy = kinds
        .iter()
        .filter(|(_, w)| pct(*w, all) >= 0.5)
        .filter_map(|(k, _)| {
            let running: HashMap<Place, f64> =
                by_kind_module[k].iter().filter(|(p, _)| !p.1).map(|(p, w)| (*p, *w)).collect();
            let total = running.values().fold(0.0, |t, w| t + w);
            (total > 0.0).then(|| {
                let modules = heaviest(&running)
                    .into_iter()
                    .filter(|(_, mw)| pct(*mw, total) >= 1.0)
                    .take(8)
                    .map(|(m, mw)| format!("{} {:.0}%", place_name(m), pct(mw, total)))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{} ({:.0}% of its samples): {modules}", kind_name(*k), pct(total, by_kind[k]))
            })
        })
        .collect::<Vec<_>>()
        .join("; ");
    out.push(format!(
        "cpu samples: busy code by thread kind (samples in a system call left out, the rest rescaled): {busy}"
    ));
    // The busiest blocks of a module, each with its share of all and the kind it ran on most.
    let top = |module: usize, n: usize| -> String {
        let mut list: Vec<(u64, f64, u16)> = blocks
            .iter()
            .filter(|((m, _), _)| *m == Some(module))
            .map(|((_, rva), (w, kinds))| {
                let kind = heaviest(kinds).first().map_or(0, |k| k.0);
                (*rva, *w, kind)
            })
            .collect();
        list.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        list.iter()
            .take(n)
            .map(|(rva, w, k)| format!("{rva:#x} {:.2}% {}", pct(*w, all), kind_name(*k)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    // The heaviest module of a sort.
    let heaviest_of = |test: &dyn Fn(&str) -> bool| {
        heaviest(&by_module)
            .into_iter()
            .find_map(|(m, _)| m.filter(|&i| test(&cx.modules[i].name)))
    };
    if let Some(own) = cx.own.filter(|i| by_module.contains_key(&Some(*i))) {
        out.push(format!(
            "cpu samples: {} {:.1}% of all, its busiest {BLOCK}-byte blocks (rva, share of all, the kind that ran it most): {}",
            cx.modules[own].name,
            pct(by_module[&Some(own)], all),
            top(own, 40)
        ));
    }
    for (what, test) in [("title", &is_title as &dyn Fn(&str) -> bool), ("driver", &is_driver)] {
        if let Some(m) = heaviest_of(test) {
            out.push(format!(
                "cpu samples: the {what}'s {} {:.1}% of all, its busiest {BLOCK}-byte blocks: {}",
                cx.modules[m].name,
                pct(by_module[&Some(m)], all),
                top(m, 20)
            ));
        }
    }
    // For scripts/cpu_samples.py: weights (millions of cycles) per kind, by module.
    for (k, w) in &kinds {
        let modules = heaviest(&by_kind_module[k])
            .into_iter()
            .map(|(m, mw)| format!("{}={:.2}", place_name(m), mega(mw)))
            .collect::<Vec<_>>()
            .join(" ");
        out.push(format!("cpu samples of \"{}\" (Mcycles): total={:.2}; modules {modules}", kind_name(*k), mega(*w)));
    }
    out
}

/// Since the run's first sample, per kind: all its cycles, those in our executable, and those
/// by 16-byte block of it. Said every 30 s ([`Since::lines`]): a block too light to be among
/// the heaviest of one interval still adds up here.
#[derive(Default)]
pub(crate) struct Since {
    kinds: HashMap<u16, (f64, f64)>,
    blocks: HashMap<(u16, u64), f64>,
}

impl Since {
    pub(crate) fn add(&mut self, samples: &[Sample], modules: &[Module], own: Option<usize>) {
        for s in samples {
            let w = s.cycles as f64;
            let kind = self.kinds.entry(s.kind).or_default();
            kind.0 += w;
            if let Some(own) = own.filter(|&i| module_of(modules, s.rip) == Some(i)) {
                kind.1 += w;
                let rva = s.rip - modules[own].base;
                *self.blocks.entry((s.kind, block_of(rva, FINE_BLOCK))).or_default() += w;
            }
        }
    }

    /// One line per kind with the `top` heaviest blocks of our executable.
    pub(crate) fn lines(&self, kinds: &[String], own: &str, top: usize) -> Vec<String> {
        let mut per: HashMap<u16, Vec<(u64, f64)>> = HashMap::new();
        for ((k, rva), w) in &self.blocks {
            per.entry(*k).or_default().push((*rva, *w));
        }
        let mut order: Vec<(u16, (f64, f64))> = self.kinds.iter().map(|(k, v)| (*k, *v)).collect();
        order.sort_by(|a, b| b.1.0.total_cmp(&a.1.0).then(a.0.cmp(&b.0)));
        order
            .into_iter()
            .map(|(k, (total, in_own))| {
                let mut blocks = per.remove(&k).unwrap_or_default();
                blocks.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
                let blocks = blocks
                    .iter()
                    .take(top)
                    .map(|(rva, w)| format!("{rva:#x}={:.2}", mega(*w)))
                    .collect::<Vec<_>>()
                    .join(" ");
                format!(
                    "cpu samples since the start of \"{}\" (Mcycles): total={:.2}; {}={:.2}; blocks {blocks}",
                    kinds.get(usize::from(k)).map_or("?", String::as_str),
                    mega(total),
                    own.replace(' ', "_"),
                    mega(in_own)
                )
            })
            .collect()
    }
}

/// The once-said line about our executable, for matching the symbols made with it.
pub(crate) fn image_line(name: &str, base: u64, size: u64, stamp: u32, pdb: Option<([u8; 16], u32, String)>) -> String {
    let pdb = pdb.map_or_else(
        || "no CodeView record".to_owned(),
        |(guid, age, path)| {
            let d1 = u32::from_le_bytes([guid[0], guid[1], guid[2], guid[3]]);
            let d2 = u16::from_le_bytes([guid[4], guid[5]]);
            let d3 = u16::from_le_bytes([guid[6], guid[7]]);
            let rest: String = guid[8..].iter().map(|b| format!("{b:02X}")).collect();
            format!("pdb {d1:08X}{d2:04X}{d3:04X}{rest}{age:X} {path}")
        },
    );
    format!("cpu samples: image {name} at {base:#x}, size {size:#x}, timestamp {stamp:08x}, {pdb}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modules() -> Vec<Module> {
        let mut m = vec![
            Module { base: 0x7ff6_0000_0000, size: 0x10_0000, name: "vodka.exe".into() },
            Module { base: 0x1_4000_0000, size: 0x200_0000, name: "larp-image-0123456789abcdef.dll".into() },
            Module { base: 0x7ffa_0000_0000, size: 0x80_0000, name: "amdxc64.dll".into() },
            Module { base: 0x7ffb_0000_0000, size: 0x20_0000, name: "ntdll.dll".into() },
        ];
        sort_modules(&mut m);
        m
    }

    #[test]
    fn blocks_and_modules() {
        assert_eq!(block_of(0x1234, 64), 0x1200);
        assert_eq!(block_of(0x123f, 16), 0x1230);
        assert_eq!(block_of(0x1240, 64), 0x1240);
        let m = modules();
        assert_eq!(module_of(&m, 0x1_4000_0000).map(|i| m[i].name.as_str()), Some("larp-image-0123456789abcdef.dll"));
        assert_eq!(module_of(&m, 0x1_41ff_ffff).map(|i| m[i].name.as_str()), Some("larp-image-0123456789abcdef.dll"));
        assert_eq!(module_of(&m, 0x1_4200_0000), None);
        assert_eq!(module_of(&m, 0x1000), None);
        assert_eq!(module_of(&m, 0x7ff6_0000_1234).map(|i| m[i].name.as_str()), Some("vodka.exe"));
        assert!(is_driver("amdxc64.dll") && is_driver("AMDXX64.DLL") && is_driver("nvwgf2umx.dll"));
        assert!(!is_driver("d3d12core.dll") && !is_driver("ntdll.dll"));
        assert!(is_title("larp-image-0123456789abcdef.dll") && !is_title("vodka.exe"));
    }

    #[test]
    fn report_shares_and_blocks() {
        let m = modules();
        let own = m.iter().position(|m| m.name == "vodka.exe");
        let kinds = vec!["larp-list-#".to_owned(), "unnamed (title, driver)".to_owned()];
        let s = |rip: u64, cycles: u64, kind: u16| Sample { rip, cycles, kind, in_call: false };
        let samples = vec![
            s(0x7ff6_0000_1234, 3_000_000, 0),
            s(0x7ff6_0000_1238, 1_000_000, 0),
            s(0x7ffa_0000_0100, 2_000_000, 0),
            s(0x1_4000_5000, 3_000_000, 1),
            s(0x7ff6_0000_1234, 500_000, 1),
            s(0x1000, 500_000, 1),
            Sample { rip: 0x7ffb_0000_0400, cycles: 10_000_000, kind: 1, in_call: true },
        ];
        let cx = Context { kinds: &kinds, modules: &m, own, wall_s: 5.0, threads: 3, dropped: 0, busy_s: 0.1, held_s: 0.005 };
        let lines = lines(&samples, &cx);
        assert!(lines[0].starts_with("cpu samples (LARP_CPU_SAMPLES) over 5.0 s: 7 samples of 3 threads, 20 Mcycles;"), "{}", lines[0]);
        assert!(lines[0].contains("the sampler used 0.020 cores and held threads stopped 1.00 ms a second"), "{}", lines[0]);
        assert!(
            lines[0].contains(
                "by module: ntdll.dll[syscall] 50.0%, vodka.exe 22.5%, larp-image-0123456789abcdef.dll 15.0%, amdxc64.dll 10.0%, (unmapped) 2.5%;"
            ),
            "{}",
            lines[0]
        );
        assert!(
            lines[0].ends_with(
                "unnamed (title, driver) 70.0%: ntdll.dll[syscall] 71%, larp-image-0123456789abcdef.dll 21%, (unmapped) 4%, vodka.exe 4%; \
                 larp-list-# 30.0%: vodka.exe 67%, amdxc64.dll 33%"
            ),
            "{}",
            lines[0]
        );
        assert_eq!(
            lines[1],
            "cpu samples: busy code by thread kind (samples in a system call left out, the rest rescaled): \
             unnamed (title, driver) (29% of its samples): larp-image-0123456789abcdef.dll 75%, (unmapped) 12%, vodka.exe 12%; \
             larp-list-# (100% of its samples): vodka.exe 67%, amdxc64.dll 33%"
        );
        assert!(lines[2].starts_with("cpu samples: vodka.exe 22.5% of all, its busiest 64-byte blocks"), "{}", lines[2]);
        assert!(lines[2].ends_with(": 0x1200 22.50% larp-list-#"), "{}", lines[2]);
        assert!(lines[3].contains("the title's larp-image-0123456789abcdef.dll 15.0% of all, its busiest 64-byte blocks: 0x5000 15.00% unnamed"));
        assert!(lines[4].contains("the driver's amdxc64.dll 10.0% of all") && lines[4].ends_with(": 0x100 10.00% larp-list-#"));
        assert_eq!(
            lines[5],
            "cpu samples of \"unnamed (title, driver)\" (Mcycles): total=14.00; modules ntdll.dll[syscall]=10.00 \
             larp-image-0123456789abcdef.dll=3.00 (unmapped)=0.50 vodka.exe=0.50"
        );
        assert_eq!(lines[6], "cpu samples of \"larp-list-#\" (Mcycles): total=6.00; modules vodka.exe=4.00 amdxc64.dll=2.00");
        assert_eq!(lines.len(), 7);
        let mut since = Since::default();
        since.add(&samples, &m, own);
        since.add(&samples[..1], &m, own);
        assert_eq!(
            since.lines(&kinds, "vodka.exe", 1),
            [
                "cpu samples since the start of \"unnamed (title, driver)\" (Mcycles): total=14.00; vodka.exe=0.50; blocks 0x1230=0.50",
                "cpu samples since the start of \"larp-list-#\" (Mcycles): total=9.00; vodka.exe=7.00; blocks 0x1230=7.00",
            ]
        );
    }

    #[test]
    fn no_samples_says_so_without_dividing_by_zero() {
        let m = modules();
        let cx = Context { kinds: &[], modules: &m, own: Some(0), wall_s: 5.0, threads: 0, dropped: 7, busy_s: 0.0, held_s: 0.0 };
        let lines = lines(&[], &cx);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("0 samples of 0 threads, 0 Mcycles (7 more not kept: buffer full)"), "{}", lines[0]);
    }

    #[test]
    fn image_line_names_the_pdb_as_symbol_servers_do() {
        let guid = [0x78, 0x56, 0x34, 0x12, 0xbc, 0x9a, 0xf0, 0xde, 1, 2, 3, 4, 5, 6, 7, 8];
        assert_eq!(
            image_line("vodka.exe", 0x7ff6_0000_0000, 0x1000, 0x6770_0000, Some((guid, 3, "vodka.pdb".into()))),
            "cpu samples: image vodka.exe at 0x7ff600000000, size 0x1000, timestamp 67700000, pdb 123456789ABCDEF001020304050607083 vodka.pdb"
        );
    }
}
