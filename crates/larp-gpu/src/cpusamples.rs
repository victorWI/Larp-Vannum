//! Larp-Vannum, in a measuring run (`LARP_CARD_TIMES`): where the processor's time goes, by
//! code. `cpuuse` says how many cores each kind of thread keeps busy; this says in which
//! module and, for our own executable, at which addresses: the title's image, vodka.exe, the
//! display driver, D3D12, the system's waits.
//!
//! A thread of its own ("vannum-cpu-samples", time-critical) wakes about every millisecond
//! and visits the process's threads in turn. A thread that used processor cycles since it was
//! last looked at (`QueryThreadCycleTime`) is stopped, its instruction pointer read and let
//! go again; the sample weighs the cycles it used since its last sample, so a thread that ran
//! twice as much counts twice as much. About `LARP_CPU_SAMPLES` samples a second (1000 by
//! default; `0`: none). That thread does nothing else: the thread list, the names, the module
//! list, the tallies and the log lines are another thread's ("vannum-cpu-tally", at normal
//! priority), so no work of the sampler's own outranks the title's threads for longer than
//! one look.
//!
//! The stopped thread may hold any lock: the heap's, the loader's, the log's, one of ours.
//! Between stopping and letting it go the sampler therefore makes exactly one call,
//! `GetThreadContext` into a context on its own stack, and stores nothing until the thread
//! runs again; the sample goes into a buffer allocated up front. The two threads share the
//! thread list and the buffer under one lock, which the sampler holds for its whole wake-up
//! and the other only to swap buffers or change the list: the sampler takes no lock while a
//! thread is stopped. It never stops itself or the other thread. Before the process ends its
//! other threads ([`stop`], from `larp_loader`'s exit), the sampler is told to stop and its
//! answer awaited, so no thread is ended while it holds another stopped.
//!
//! Every 5 s it says (`tally`): the share of the sampled cycles by module, per thread kind as
//! `cpuuse` names them, also with the samples in a system call left out ("busy code"); the
//! busiest 64-byte blocks of vodka.exe, of the title's image and of the driver; and per kind,
//! for `scripts/cpu_samples.py`, the weights by module. Every 30 s, since the start, per kind:
//! the weights by 16-byte block of vodka.exe. Once: where vodka.exe is, its link time and the
//! identity of its PDB, which the release publishes with its link map (`vodka-symbols.zip`).
//!
//! A sample in ntdll or win32u at an address just after a `syscall` instruction is marked
//! `[syscall]`: the thread was in the system when it was looked at (most often waiting). Its
//! cycles were used since the last look, somewhere before the wait: a thread that works in
//! short bursts and then waits shows as its waits.

mod tally;

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HMODULE};
use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, CONTEXT_CONTROL_AMD64, GetThreadContext, ReadProcessMemory};
use windows_sys::Win32::System::ProcessStatus::{K32EnumProcessModules, K32GetModuleBaseNameW, K32GetModuleInformation, MODULEINFO};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, GetCurrentThreadId, GetExitCodeThread, OpenThread, ResumeThread, SetThreadPriority,
    SuspendThread, THREAD_GET_CONTEXT, THREAD_PRIORITY_TIME_CRITICAL, THREAD_QUERY_LIMITED_INFORMATION, THREAD_SUSPEND_RESUME,
};

use tally::{Module, Sample};

// Not through windows-sys: its feature (`Win32_System_WindowsProgramming`) would change the
// crate's build, and with it every symbol name the play counts of scripts/PGO.md are kept
// under.
#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryThreadCycleTime(thread: HANDLE, cycles: *mut u64) -> windows_sys::core::BOOL;
}

/// Samples a second when `LARP_CPU_SAMPLES` asks for no other number.
const RATE: u32 = 1000;
/// Samples kept between two reports at most.
const KEPT: usize = 32 * 1024;
/// Samples taken in one wake-up at most (a coarse timer wakes the sampler every 15.6 ms).
const MAX_TOKENS: f64 = 64.0;
/// Threads looked at in one wake-up at most (each look is a system call).
const MAX_VISITS: usize = 32;
const REFRESH: Duration = Duration::from_secs(2);
const REPORT: Duration = Duration::from_secs(5);
/// How often the blocks since the start are said, and how many per kind.
const SINCE: Duration = Duration::from_secs(30);
const SINCE_TOP: usize = 400;
/// How long [`stop`] waits for the sampler's answer at most.
const STOP_WAIT: Duration = Duration::from_millis(50);

/// `LARP_CPU_SAMPLES`: samples a second (100 to 20000), `0` for none; anything else, or
/// unset, is the default rate.
fn rate() -> u32 {
    rate_of(std::env::var("LARP_CPU_SAMPLES").ok().as_deref())
}

fn rate_of(value: Option<&str>) -> u32 {
    match value.map(str::trim) {
        Some("0") => 0,
        Some(n) => n.parse::<u32>().ok().filter(|&n| n > 1).map_or(RATE, |n| n.clamp(100, 20_000)),
        None => RATE,
    }
}

/// Asked to stop ([`stop`]); the sampler checks it before each thread it stops.
static STOP: AtomicBool = AtomicBool::new(false);
/// The sampler has begun (and checks [`STOP`] from then on).
static RUNNING: AtomicBool = AtomicBool::new(false);
/// The sampler's answer to [`STOP`]: it holds no thread stopped and stops none again.
static STOPPED: AtomicBool = AtomicBool::new(false);
/// A `ResumeThread` failed (said once, by the other thread).
static RESUME_FAILED: AtomicBool = AtomicBool::new(false);

/// Starts the sampler once; called only in a measuring run (`crate::cpuuse::line`).
pub(crate) fn start() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let rate = rate();
        if rate == 0 {
            tracing::info!("cpu samples: off (LARP_CPU_SAMPLES=0)");
            return;
        }
        let _ = std::thread::Builder::new().name("vannum-cpu-tally".into()).spawn(move || tally_loop(rate));
    });
}

/// Stops the sampler for good and waits (50 ms at most) until it holds no thread stopped:
/// called before the process ends its other threads, which could end the sampler while it
/// holds one. Takes no lock and allocates nothing; free when the sampler never started.
pub fn stop() {
    STOP.store(true, SeqCst);
    if !RUNNING.load(SeqCst) {
        return;
    }
    let until = Instant::now() + STOP_WAIT;
    while !STOPPED.load(SeqCst) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// `GetThreadContext` wants a 16-byte aligned context.
#[repr(C, align(16))]
struct Aligned(CONTEXT);

/// The instruction pointer of `thread`, stopped for the one call that reads it.
///
/// # Safety
/// `thread` is a handle with `THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT` to a thread that is
/// not the calling one.
#[inline(always)]
unsafe fn rip_of(thread: HANDLE, context: &mut Aligned) -> Option<u64> {
    context.0.ContextFlags = CONTEXT_CONTROL_AMD64;
    // SAFETY: as the caller promises. From SuspendThread to ResumeThread: no allocation, no
    // log, no lock, no other call; the context is the caller's, already in memory.
    let (ok, resumed) = unsafe {
        if SuspendThread(thread) == u32::MAX {
            return None;
        }
        let ok = GetThreadContext(thread, &mut context.0) != 0;
        (ok, ResumeThread(thread) != u32::MAX)
    };
    if !resumed {
        RESUME_FAILED.store(true, SeqCst);
    }
    ok.then_some(context.0.Rip)
}

fn cycles_of(thread: HANDLE) -> Option<u64> {
    let mut cycles = 0;
    // SAFETY: a handle with THREAD_QUERY_LIMITED_INFORMATION; writes one u64.
    (unsafe { QueryThreadCycleTime(thread, &mut cycles) } != 0).then_some(cycles)
}

struct Watched {
    id: u32,
    /// The thread's handle (a `HANDLE`, kept as a number so the list can be shared).
    handle: usize,
    kind: u16,
    /// Its cycles at its last sample (or when it was first seen).
    last: u64,
    sampled: bool,
}

/// What the two threads share, under [`SHARED`].
struct Shared {
    threads: Vec<Watched>,
    cursor: usize,
    /// Allocated once; `taken` of them hold this interval's samples.
    samples: Box<[Sample]>,
    taken: usize,
    dropped: u64,
    busy: Duration,
    held: Duration,
}

static SHARED: Mutex<Option<Shared>> = Mutex::new(None);

fn shared() -> std::sync::MutexGuard<'static, Option<Shared>> {
    SHARED.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    /// One wake-up's samples, `tokens` of them at most. `me`: the sampler's thread.
    fn tick(&mut self, tokens: &mut f64, context: &mut Aligned, me: u32) {
        let n = self.threads.len();
        let mut visits = 0;
        while *tokens >= 1.0 && visits < n.min(MAX_VISITS) && !STOP.load(SeqCst) {
            visits += 1;
            let t = &mut self.threads[self.cursor];
            self.cursor = (self.cursor + 1) % n;
            if t.id == me {
                continue;
            }
            let handle = t.handle as HANDLE;
            let Some(cycles) = cycles_of(handle) else { continue };
            if cycles <= t.last {
                continue; // it has not run since its last sample
            }
            *tokens -= 1.0;
            if self.taken == self.samples.len() {
                self.dropped += 1;
                t.last = cycles; // its weight is lost with the sample, not given to the next
                continue;
            }
            let from = Instant::now();
            // SAFETY: our handle, opened with these rights; not this thread (above).
            let rip = unsafe { rip_of(handle, context) };
            self.held += from.elapsed();
            if let Some(rip) = rip {
                self.samples[self.taken] = Sample { rip, cycles: cycles - t.last, kind: t.kind, in_call: false };
                self.taken += 1;
                t.last = cycles;
                t.sampled = true;
            }
        }
    }
}

/// The sampler: wake-ups and samples, nothing else.
fn sample_loop(rate: u32) {
    // SAFETY: this thread's own priority and id. Time-critical: a stopped thread waits for the
    // sampler to be scheduled again, and must not wait behind the title's threads.
    let me = unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        GetCurrentThreadId()
    };
    // SAFETY: a zeroed CONTEXT is valid; on this thread's stack for good, so a sample writes
    // into memory already there.
    let mut context = Aligned(unsafe { std::mem::zeroed() });
    RUNNING.store(true, SeqCst);
    let mut last = Instant::now();
    let mut tokens = 0.0;
    loop {
        if STOP.load(SeqCst) {
            STOPPED.store(true, SeqCst);
            loop {
                std::thread::sleep(Duration::from_secs(3600));
            }
        }
        std::thread::sleep(Duration::from_millis(1));
        let now = Instant::now();
        tokens = (tokens + now.duration_since(last).as_secs_f64() * f64::from(rate)).min(MAX_TOKENS);
        last = now;
        let mut guard = shared();
        if let Some(s) = guard.as_mut() {
            s.tick(&mut tokens, &mut context, me);
            s.busy += now.elapsed();
        }
    }
}

/// The other thread's own state: the kinds' names, the spare buffer, the modules.
struct Tally {
    me: u32,
    kinds: Vec<String>,
    spare: Box<[Sample]>,
    modules: Vec<Module>,
    own: Option<usize>,
    since: tally::Since,
}

impl Tally {
    fn kind(&mut self, name: &str) -> u16 {
        let group = crate::cpuuse::group_of(name);
        let i = self.kinds.iter().position(|k| *k == group).unwrap_or_else(|| {
            self.kinds.push(group);
            self.kinds.len() - 1
        });
        i.min(usize::from(u16::MAX)) as u16
    }

    /// The process's threads again: those that ended let go, new ones opened, every name
    /// asked again (a thread may be named after it starts). The names are asked without the
    /// shared lock.
    fn refresh_threads(&mut self) {
        let mut ids = Vec::with_capacity(256);
        crate::cpuuse::each_thread(|id| ids.push(id));
        ids.retain(|&id| id != self.me);
        ids.sort_unstable();
        let kinds: Vec<u16> = ids.iter().map(|&id| self.kind(&crate::stall::name_of(id))).collect();
        let kind_of = |id: u32| ids.binary_search(&id).ok().map(|i| kinds[i]);
        let mut guard = shared();
        let Some(s) = guard.as_mut() else { return };
        // A thread that ended may leave its id to a new one while its handle still names it.
        s.threads.retain_mut(|t| {
            let mut code = 0;
            // SAFETY: our handle; writes one u32.
            let alive = unsafe { GetExitCodeThread(t.handle as HANDLE, &mut code) } != 0 && code == 259; // STILL_ACTIVE
            match kind_of(t.id).filter(|_| alive) {
                Some(kind) => {
                    t.kind = kind;
                    true
                }
                None => {
                    // SAFETY: our handle, closed once.
                    unsafe { CloseHandle(t.handle as HANDLE) };
                    false
                }
            }
        });
        let mut known: Vec<u32> = s.threads.iter().map(|t| t.id).collect();
        known.sort_unstable();
        for (&id, &kind) in ids.iter().zip(&kinds) {
            if known.binary_search(&id).is_ok() {
                continue;
            }
            // SAFETY: opens a handle we close when the thread ends.
            let handle = unsafe { OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_LIMITED_INFORMATION, 0, id) };
            if handle.is_null() {
                continue;
            }
            let Some(last) = cycles_of(handle) else {
                // SAFETY: just opened.
                unsafe { CloseHandle(handle) };
                continue;
            };
            s.threads.push(Watched { id, handle: handle as usize, kind, last, sampled: false });
        }
        s.cursor %= s.threads.len().max(1);
    }

    fn refresh_modules(&mut self) {
        let (mut modules, own) = modules();
        tally::sort_modules(&mut modules);
        self.own = own.and_then(|base| modules.iter().position(|m| m.base == base));
        self.modules = modules;
    }

    fn report(&mut self, wall: Duration) {
        // The interval's samples, by swapping buffers: the sampler goes on at once.
        let (taken, dropped, busy, held, threads) = {
            let mut guard = shared();
            let Some(s) = guard.as_mut() else { return };
            std::mem::swap(&mut s.samples, &mut self.spare);
            let threads = s.threads.iter().filter(|t| t.sampled).count();
            for t in &mut s.threads {
                t.sampled = false;
            }
            let out = (s.taken, s.dropped, s.busy, s.held, threads);
            (s.taken, s.dropped, s.busy, s.held) = (0, 0, Duration::ZERO, Duration::ZERO);
            out
        };
        self.refresh_modules();
        let samples = &mut self.spare[..taken];
        // Only the system's own stubs make system calls.
        let calls: Vec<bool> = self.modules.iter().map(|m| matches!(m.name.to_ascii_lowercase().as_str(), "ntdll.dll" | "win32u.dll")).collect();
        let mut at_call: HashMap<u64, bool> = HashMap::new();
        for s in samples.iter_mut() {
            s.in_call = tally::module_of(&self.modules, s.rip).is_some_and(|m| calls[m])
                && *at_call.entry(s.rip).or_insert_with(|| after_syscall(s.rip));
        }
        self.since.add(samples, &self.modules, self.own);
        let cx = tally::Context {
            kinds: &self.kinds,
            modules: &self.modules,
            own: self.own,
            wall_s: wall.as_secs_f64(),
            threads,
            dropped,
            busy_s: busy.as_secs_f64(),
            held_s: held.as_secs_f64(),
        };
        for line in tally::lines(samples, &cx) {
            tracing::info!("{line}");
        }
        if RESUME_FAILED.swap(false, SeqCst) {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| tracing::warn!("cpu samples: a thread could not be let go again (ResumeThread failed)"));
        }
    }

    fn since_lines(&self) {
        let own = self.own.map_or("vodka.exe", |i| self.modules[i].name.as_str());
        for line in self.since.lines(&self.kinds, own, SINCE_TOP) {
            tracing::info!("{line}");
        }
    }
}

/// Whether the two bytes before `rip` are a `syscall` instruction (0f 05). Read through
/// `ReadProcessMemory`: the code may have been unmapped since the sample.
fn after_syscall(rip: u64) -> bool {
    let mut bytes = [0u8; 2];
    let mut read = 0;
    // SAFETY: reads two bytes of our own process into `bytes`; fails, not faults, if unmapped.
    let ok = unsafe {
        ReadProcessMemory(GetCurrentProcess(), rip.wrapping_sub(2) as usize as *const _, bytes.as_mut_ptr().cast(), 2, &mut read)
    } != 0;
    ok && read == 2 && bytes == [0x0f, 0x05]
}

/// The process's modules, and our executable's base.
fn modules() -> (Vec<Module>, Option<u64>) {
    let mut out = Vec::new();
    // SAFETY: plain queries of this process into buffers of the sizes passed.
    unsafe {
        let process = GetCurrentProcess();
        let mut handles: Vec<HMODULE> = vec![std::ptr::null_mut(); 512];
        loop {
            let bytes = (handles.len() * size_of::<HMODULE>()) as u32;
            let mut needed = 0;
            if K32EnumProcessModules(process, handles.as_mut_ptr(), bytes, &mut needed) == 0 {
                return (out, None);
            }
            let count = needed as usize / size_of::<HMODULE>();
            if count <= handles.len() {
                handles.truncate(count);
                break;
            }
            handles.resize(count + 64, std::ptr::null_mut());
        }
        let mut name = [0u16; 260];
        for module in handles {
            let mut info: MODULEINFO = std::mem::zeroed();
            if K32GetModuleInformation(process, module, &mut info, size_of::<MODULEINFO>() as u32) == 0 {
                continue;
            }
            let n = K32GetModuleBaseNameW(process, module, name.as_mut_ptr(), name.len() as u32) as usize;
            out.push(Module {
                base: info.lpBaseOfDll as u64,
                size: u64::from(info.SizeOfImage),
                name: String::from_utf16_lossy(&name[..n.min(name.len())]),
            });
        }
        // The module this code is in (`GetModuleHandle(NULL)` may be answered for the title).
        let here = modules as fn() -> (Vec<Module>, Option<u64>) as usize as u64;
        let own = out.iter().find(|m| here.wrapping_sub(m.base) < m.size).map(|m| m.base);
        (out, own)
    }
}

/// The once-said line: where our executable is, when it was linked, and its PDB's identity.
fn image_line(modules: &[Module], own: Option<usize>) -> Option<String> {
    let m = &modules[own?];
    let base = m.base as usize;
    let at = |offset: usize| -> u32 {
        // SAFETY: inside our own executable's headers and debug directory, mapped for as long
        // as the process runs; offsets checked against the image's size.
        unsafe { ((base + offset) as *const u32).read_unaligned() }
    };
    let inside = |offset: usize, len: usize| offset.checked_add(len).is_some_and(|end| end as u64 <= m.size);
    let nt = at(0x3c) as usize;
    if !inside(nt, 0x108) || at(nt) != 0x4550 {
        return None;
    }
    let stamp = at(nt + 8);
    let size = at(nt + 0x50);
    // The debug directory: data directory 6 of the PE32+ optional header (at NT + 0x18 + 0x70).
    let mut pdb = None;
    if at(nt + 0x18 + 0x6c) > 6 {
        let (dir, len) = (at(nt + 0xb8) as usize, at(nt + 0xbc) as usize);
        for entry in (0..len / 28).map(|i| dir + 28 * i).filter(|&e| inside(e, 28)) {
            let (kind, data_len, data) = (at(entry + 12), at(entry + 16) as usize, at(entry + 20) as usize);
            if kind != 2 || data_len < 24 || !inside(data, data_len) || at(data) != 0x5344_5352 {
                continue; // not CodeView "RSDS"
            }
            let mut guid = [0u8; 16];
            for (i, b) in guid.iter_mut().enumerate() {
                // SAFETY: inside the record, checked above.
                *b = unsafe { *((base + data + 4 + i) as *const u8) };
            }
            let age = at(data + 20);
            // SAFETY: the record's bytes, checked above.
            let path = unsafe { std::slice::from_raw_parts((base + data + 24) as *const u8, data_len - 24) };
            let path = path.split(|&b| b == 0).next().unwrap_or_default();
            pdb = Some((guid, age, String::from_utf8_lossy(path).into_owned()));
            break;
        }
    }
    Some(tally::image_line(&m.name, m.base, u64::from(size), stamp, pdb))
}

/// The other thread: the thread list, the modules, the reports; at normal priority.
fn tally_loop(rate: u32) {
    let mut t = Tally {
        // SAFETY: a plain query.
        me: unsafe { GetCurrentThreadId() },
        kinds: Vec::new(),
        spare: vec![Sample::default(); KEPT].into_boxed_slice(),
        modules: Vec::new(),
        own: None,
        since: tally::Since::default(),
    };
    t.refresh_modules();
    match image_line(&t.modules, t.own) {
        Some(line) => tracing::info!("{line}; {rate} samples a second (LARP_CPU_SAMPLES)"),
        None => tracing::info!("cpu samples: {rate} a second (LARP_CPU_SAMPLES); our executable's headers not read"),
    }
    *shared() = Some(Shared {
        threads: Vec::new(),
        cursor: 0,
        samples: vec![Sample::default(); KEPT].into_boxed_slice(),
        taken: 0,
        dropped: 0,
        busy: Duration::ZERO,
        held: Duration::ZERO,
    });
    t.refresh_threads();
    if std::thread::Builder::new().name("vannum-cpu-samples".into()).spawn(move || sample_loop(rate)).is_err() {
        return;
    }
    let start = Instant::now();
    let (mut refreshed, mut reported, mut said) = (start, start, start);
    while !STOP.load(SeqCst) {
        std::thread::sleep(Duration::from_millis(250));
        let now = Instant::now();
        if now.duration_since(refreshed) >= REFRESH {
            t.refresh_threads();
            refreshed = now;
        }
        if now.duration_since(reported) >= REPORT {
            t.report(now.duration_since(reported));
            reported = now;
        }
        if now.duration_since(said) >= SINCE {
            t.since_lines();
            said = now;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::rate_of;

    #[test]
    fn the_switch_reads_as_a_rate() {
        assert_eq!(rate_of(None), 1000);
        assert_eq!(rate_of(Some("0")), 0);
        assert_eq!(rate_of(Some(" 0 ")), 0);
        assert_eq!(rate_of(Some("1")), 1000);
        assert_eq!(rate_of(Some("on")), 1000);
        assert_eq!(rate_of(Some("")), 1000);
        assert_eq!(rate_of(Some("50")), 100);
        assert_eq!(rate_of(Some("8000")), 8000);
        assert_eq!(rate_of(Some("100000")), 20_000);
    }
}
