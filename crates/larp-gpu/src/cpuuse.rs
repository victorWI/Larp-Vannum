//! Larp-Vannum, with `LARP_CARD_TIMES`: how much of the processor each kind of thread used
//! since the last report, as cores kept busy (1.0 = one hardware thread the whole time).
//!
//! 0.5.13 showed the card idle half of each frame and the title's recording spread over the
//! whole of it: the frame waits on the processor's side. This line says on which threads:
//! the title's own (mostly unnamed), the list translators (`larp-list-#`), the pipeline
//! makers, the submission threads, storage and audio. Threads are grouped by their name
//! (`SetThreadDescription`) with the numbers taken out; the busiest single threads follow.

use std::collections::HashMap;
use std::sync::Mutex;

use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetThreadTimes, OpenThread, THREAD_QUERY_LIMITED_INFORMATION};

struct Seen {
    /// Per thread id: its name and its processor time (100 ns) at the last report.
    threads: HashMap<u32, (String, u64)>,
    at: std::time::Instant,
}

static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

/// A thread's name with its numbers taken out, so the members of a pool add up.
pub(crate) fn group_of(name: &str) -> String {
    if name.is_empty() {
        return "unnamed (title, driver)".to_owned();
    }
    let mut out = String::with_capacity(name.len());
    let mut last_hash = false;
    for c in name.chars() {
        if c.is_ascii_digit() {
            if !last_hash {
                out.push('#');
            }
            last_hash = true;
        } else {
            out.push(c);
            last_hash = false;
        }
    }
    out
}

fn ticks(t: FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
}

/// Calls `each` with the id of every thread of this process (a Toolhelp snapshot: a few
/// milliseconds for every thread on the system).
pub(crate) fn each_thread(mut each: impl FnMut(u32)) {
    // SAFETY: a snapshot handle opened and closed here; entries are plain data.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return;
        }
        let me = GetCurrentProcessId();
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
        let mut more = Thread32First(snap, &mut entry) != 0;
        while more {
            if entry.th32OwnerProcessID == me {
                each(entry.th32ThreadID);
            }
            more = Thread32Next(snap, &mut entry) != 0;
        }
        CloseHandle(snap);
    }
}

/// Every thread of this process: id and processor time (user + kernel, 100 ns).
fn threads() -> Vec<(u32, u64)> {
    let mut out = Vec::new();
    each_thread(|id| {
        // SAFETY: a handle opened and closed here; the times are plain data.
        unsafe {
            let handle = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, id);
            if !handle.is_null() {
                let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
                let (mut a, mut b, mut kernel, mut user) = (zero, zero, zero, zero);
                if GetThreadTimes(handle, &mut a, &mut b, &mut kernel, &mut user) != 0 {
                    out.push((id, ticks(kernel) + ticks(user)));
                }
                CloseHandle(handle);
            }
        }
    });
    out
}

/// With the card's times: starts the reporting thread once. A snapshot of every thread on the
/// system takes a few milliseconds, so it is not taken on a frame's thread.
pub(crate) fn line() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    if !crate::cardzones::times() {
        return;
    }
    crate::cpusamples::start();
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new().name("vannum-cpu-use".into()).spawn(|| loop {
            report();
            std::thread::sleep(std::time::Duration::from_secs(5));
        });
    });
}

/// One report line. The first call only takes the counts.
fn report() {
    let now = std::time::Instant::now();
    let current = threads();
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let before = seen.take();
    let mut next = HashMap::with_capacity(current.len());
    let mut groups: HashMap<String, (f64, usize)> = HashMap::new();
    let mut single: Vec<(f64, String, u32)> = Vec::new();
    let wall = before.as_ref().map_or(0.0, |b| now.duration_since(b.at).as_secs_f64());
    for (id, time) in current {
        // A name is asked once per thread: threads keep theirs.
        let (name, last) = match before.as_ref().and_then(|b| b.threads.get(&id)) {
            Some((name, last)) => (name.clone(), Some(*last)),
            None => (crate::stall::name_of(id), None),
        };
        if wall > 0.0 {
            let used = time.saturating_sub(last.unwrap_or(time)) as f64 / 1e7 / wall;
            let group = groups.entry(group_of(&name)).or_default();
            group.0 += used;
            group.1 += 1;
            single.push((used, name.clone(), id));
        }
        next.insert(id, (name, time));
    }
    *seen = Some(Seen { threads: next, at: now });
    drop(seen);
    if wall <= 0.0 {
        return;
    }
    let total: f64 = groups.values().map(|g| g.0).sum();
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
    single.sort_by(|a, b| b.0.total_cmp(&a.0));
    let logical = std::thread::available_parallelism().map_or(0, |n| n.get());
    let by_group = groups
        .iter()
        .filter(|(_, (used, _))| *used >= 0.02)
        .map(|(name, (used, n))| format!("{name} {used:.2} ({n})"))
        .collect::<Vec<_>>()
        .join(", ");
    let busiest = single
        .iter()
        .take(12)
        .map(|(used, name, id)| format!("{} {used:.2}", if name.is_empty() { format!("#{id}") } else { name.clone() }))
        .collect::<Vec<_>>()
        .join(", ");
    tracing::info!(
        "processor use by thread kind (LARP_CARD_TIMES), cores kept busy over {wall:.1} s: all {total:.2} of {logical}; \
         by kind (threads): {by_group}; the busiest threads: {busiest}"
    );
}

#[cfg(test)]
mod tests {
    use super::group_of;

    #[test]
    fn pools_add_up_under_one_name() {
        assert_eq!(group_of("larp-list-11"), "larp-list-#");
        assert_eq!(group_of("larp XMA decoder 2"), "larp XMA decoder #");
        assert_eq!(group_of(""), "unnamed (title, driver)");
        assert_eq!(group_of("larp-pipelines-3"), "larp-pipelines-#");
    }
}
