//! Reuse of translations between frames: what of a frame's translation the
//! frame before already did, measured (`LARP_CARD_TIMES`); nothing here
//! changes what is translated.
//!
//! # Design note: where reuse is safe and where it is not
//!
//! **The path.** A title list's calls are written down as a stream of words
//! (`crate::list::thin`): each call its arguments, and copies of what they
//! point at (viewports, vertex and index buffer views, render target
//! records, root constants). The `larp-list-#` threads run the stream call
//! by call onto a host list. State calls only change `crate::draw::State`
//! (the pipeline, root tables by handle with the layout of the fill just
//! before, root views by address, root constants, buffers, targets). A draw
//! or dispatch then does the work, in `State::bind` and after it:
//!
//! - the fixed state replayed, pending barriers sent, heaps, root signature
//!   and pipeline set where they changed;
//! - per stage, the lists its tables are read through (`table_lists`): each
//!   entry's 32-byte record read from the title's heap at the table's handle,
//!   resolved to a host resource (host copies, shadows, pieces, the fed heap),
//!   a shader view made at a slot of the host list's own where none shows it
//!   yet (`srv_creates`: ~4,000 a frame; ~1,500–3,000 of them views into the
//!   fed heap), the list's words written into the list's scratch memory and a
//!   view of that chunk made;
//! - promoted root views and tables, user data and root constants packed and
//!   sent (only what differs from what the host list has, `sent`);
//! - title memory by address made ready, vertex and index buffers found and
//!   asked to be refreshed before the submission (`input_buffers`), the
//!   targets' uses noted for barriers; then the driver's draw call.
//!
//! **What it depends on.** (1) The stream's words. (2) Bytes outside the
//! stream read at translation: the descriptor records at the tables' handles
//! (transient tables are written by the title in a new place every frame,
//! persistent ones rewritten once a frame), the title's layouts. (3) Our own
//! state of the title's objects: which host copy a resource has now, its
//! epochs (`refresh_key`, `buffer_seq`, `texture_writes`, `stage::moved`,
//! `published`), residency and paging, whether a piece's system copy lives.
//! (4) The host list itself: its own descriptor slots (freed when it has
//! run), its scratch memory and upload blocks, the resources it holds until
//! it has run, its record of uses for barriers.
//!
//! **What is new every frame.** Upload blocks (`UPLOAD`), constant buffer
//! addresses in the title's rings (root views and constant buffer views in
//! tables), transient tables' handles, the host list's slots and scratch,
//! the frame's epochs. Every cache there is today is keyed on some of these
//! and lives as long as one host list: the host-keyed view cache
//! (`HostViewKey`, per host list), the carried lists (`Carries`: a list
//! built from the one of the fill before at its root slot, in the same list),
//! the promoted stage cache, `staged_memo`. None of them can hit in the next
//! frame by construction: their slots and scratch are gone by then.
//!
//! **Where reuse is safe.**
//! - *Pure derivations of bytes*: a layout's decoding (cached already,
//!   `layout_cache_hits`), and the host descriptor a 32-byte record yields
//!   for a given host copy of its resource. A content-keyed store of such
//!   descriptors in a CPU-only heap, copied into the list's slot
//!   (`CopyDescriptorsSimple`) instead of made (`Create*View`), is exact as
//!   long as its key holds the host resource it was made of *and* the store
//!   holds that resource (so its address is not given to another), with the
//!   epochs that decide which host copy a record means. Bounded saving: the
//!   creates repeated from the frame before (`srv_repeat_prev_frame` ~500–900)
//!   at well under a microsecond each: about a millisecond of 130.
//! - *A table's list keyed by its bytes*: what a stage reads through a table
//!   is a function of (layout, the records' bytes, the stage's plan, the
//!   resolution epochs). Kept across frames it would need slots of its own
//!   in the shader-visible heap that outlive host lists (retired by the
//!   card's progress, not by a list), and every entry's per-use work would
//!   still have to be done each time: refresh requests for buffers the CPU
//!   writes, holds for the list, uses for barriers. What a hit saves is the
//!   resolution and the view making, not the bookkeeping.
//!
//! **Where it is not.**
//! - *Replaying a whole host list or a draw's recorded commands*: the
//!   uploads, constant addresses, transient tables, scratch, the refreshes and
//!   barrier uses differ every frame, and D3D12 bundles cannot carry
//!   barriers, targets or descriptor heaps changes. Only a draw whose every
//!   input is the same as recorded (the "as recorded" key below) could be
//!   replayed, and even it reads constant buffers the title rewrote in
//!   place, which the refresh of host copies must still see.
//! - *Anything keyed by a title address alone*: a resource released and
//!   another made at its address, a heap range written again, a table's
//!   handle given to the next frame's table — all look the same by address.
//!   A key must hold the bytes, or an epoch that every such change moves.
//! - *Constant buffer views*: in tables and at root slots they name the
//!   title's per-frame rings; a list keyed with them misses every frame, a
//!   list keyed without them has to resolve them again at each use.
//!
//! **Main correctness hazards** of any cache built on this: a key that
//! misses an input (a record's byte, the host copy that a resource has now,
//! a piece's life); a host descriptor slot or scratch chunk reused while a
//! submission in flight still reads it; a resource the cached views name
//! released while they stand (the key's addresses then name something
//! else); skipping per-use work (refresh, holds, barrier uses) that the
//! cached result does not carry; persistent tables read during their
//! rewrite (`thin::drain`).
//!
//! **Conclusion (from the code, before numbers).** Feasible only as a
//! cache of *table lists and views keyed by the records' bytes*, with slots
//! of its own that outlive host lists; not as a replay of recorded draws or
//! lists. What it can save is the resolution of entries and the making of
//! views; the per-use work (refreshes, holds, barrier uses, root arguments,
//! the driver's calls) stays. If the tables' lists are a third to a half of
//! the ~20 µs a draw costs and about half of the tables' bytes repeat (the
//! constant buffer views in them do not), that is 15–25 % of the
//! translators' time, 20–30 core-ms of ~130 a frame. The frame gains only
//! where a submission waits for translation, so a few per cent, not a
//! multiple. The cross-frame view store alone is about a millisecond. The
//! report gives the bound with the key such a cache would use: the time of
//! the tables' lists that falls to tables whose bytes (or views' bytes)
//! were met in the frames before ("a cache of the tables' lists kept across
//! frames could save at most …").
//!
//! **Reading the report.** A key is counted in the title frame its list was
//! begun in (not the frame when a thread of ours got to it). "Seen in the 2
//! frames before": the key was last met in one of the two title frames
//! before (what a cache kept across frames could hit). "Earlier in this
//! frame": met already in this frame (what a cache within a frame would
//! hit, where the host list's own caches do not already). The time shares
//! are of the draws' own time with the state calls before each, of the
//! lists' whole translation, and for tables of the tables' lists' time of
//! the draws they were bound for, shared out by how many of a draw's
//! tables were met before; all without this measurement's own time.
//!
//! What the shares are, exactly: the share of keys met before, where a key
//! holds what is listed for it below and nothing else. They lean high where
//! a key leaves out what a translation reads: addresses of title objects
//! (pipelines, resources in records) stand for the objects, so one released
//! and another made at its address counts as the same; a draw's root slots
//! are those the title set while its pipeline was bound, in any list so far
//! (a slot the pipeline reads but only inherits from another pipeline's
//! setting is left out); by shape, all that is left out on purpose. They
//! lean low where a key holds what a cache need not: a pipeline's slots
//! learned later change its keys once; as recorded and with tables by
//! bytes, the targets' resources (the back buffer turns over every frame).
//!
//! **What is measured** (with the card's time asked for, `LARP_CARD_TIMES`,
//! and nothing otherwise but one test per translated chunk and per bind, and
//! a branch on a local per call): per draw and dispatch, three keys of what
//! its translation reads, each looked for among the keys of its frame and of
//! the two before. All hold the call and its arguments, the pipeline, the
//! heaps, the root slots of the pipeline's kind its pipeline is known to
//! take (above), and for draws the fixed state and vertex buffers (and the
//! index buffer of an indexed draw):
//! *as recorded* (every word as the stream has it, tables by handle),
//! *with tables by bytes* (tables by their layout and records' bytes), and
//! *by shape* (tables by the bytes of their shader and unordered views,
//! constant buffer views left out; root view addresses, root constants'
//! values, vertex and index buffer addresses, indirect argument and count
//! buffers and the targets' resources left out: what a cache that patched
//! those would be keyed on). The time of the draw and of the state calls
//! before it is counted by the class of its key. Per table bind, its bytes'
//! keys (a table of more than 4096 records, or one nothing describes, is
//! counted as unkeyed and keyed by its handle); per title list, its whole
//! stream as recorded and by shape. And where the translators' time goes:
//! state calls, draws (of them `bind`, of that the tables' lists, inputs and
//! targets) and the calls made on the list itself (barriers, copies, clears,
//! reset, close).

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Whether this run measures (the card's time asked for).
#[inline(always)]
pub(crate) fn on() -> bool {
    // 0.6.0: asked for only (`LARP_REUSE_METER=1`). Its answer is in (0.5.19: a cache across
    // frames could save at most ~3 % of the translators' time), and it cost a measuring run
    // about a third more translator time, which clouds the other tests.
    static WANTED: OnceLock<bool> = OnceLock::new();
    crate::cardzones::times() && *WANTED.get_or_init(|| std::env::var("LARP_REUSE_METER").is_ok_and(|v| v.trim() == "1"))
}

/// A moment to measure ticks against: an instant and the ticks then.
static BASE: OnceLock<(std::time::Instant, u64)> = OnceLock::new();

/// The processor's tick count (nanoseconds since [`BASE`] where there is
/// no time stamp counter).
#[inline(always)]
pub(crate) fn ticks() -> u64 {
    #[cfg(target_arch = "x86_64")]
    {
        // SAFETY: reads the time stamp counter.
        #[allow(unused_unsafe)]
        unsafe {
            core::arch::x86_64::_rdtsc()
        }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        base().0.elapsed().as_nanos() as u64
    }
}

fn base() -> &'static (std::time::Instant, u64) {
    BASE.get_or_init(|| {
        #[cfg(target_arch = "x86_64")]
        // SAFETY: reads the time stamp counter.
        let t = unsafe { core::arch::x86_64::_rdtsc() };
        #[cfg(not(target_arch = "x86_64"))]
        let t = 0;
        (std::time::Instant::now(), t)
    })
}

/// Where the translators' time goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Phase {
    /// All of a chunk's translation.
    Translate = 0,
    /// State calls (pipeline, tables, roots, buffers, targets, fixed state).
    State = 1,
    /// Draws and dispatches.
    Draw = 2,
    /// Calls made on the list itself: barriers, copies, clears, reset, close.
    Call = 3,
    /// `State::bind`, in draws and dispatches.
    Bind = 4,
    /// The lists of the stages' tables, in `bind`.
    Tables = 5,
    /// Vertex and index buffers and the targets' uses, after `bind`.
    Inputs = 6,
    /// This measurement's own work (keys and their lookups).
    Measure = 7,
}
const PHASES: usize = 8;

static PHASE_TICKS: [AtomicU64; PHASES] = [const { AtomicU64::new(0) }; PHASES];
/// Chunks translated, measured.
static CHUNKS: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// The thread translates a chunk of a stream, measured.
    static IN_TRANSLATE: Cell<bool> = const { Cell::new(false) };
    /// Ticks of [`Phase::Bind`], [`Phase::Tables`] and [`Phase::Inputs`]
    /// of the chunk under way.
    static NESTED: [Cell<u64>; 3] = const { [const { Cell::new(0) }; 3] };
}

/// A phase timed until dropped, inside a measured translation only.
pub(crate) struct Timed(Option<(usize, u64)>);

impl Drop for Timed {
    #[inline]
    fn drop(&mut self) {
        if let Some((i, at)) = self.0 {
            let dt = ticks().wrapping_sub(at);
            NESTED.with(|n| n[i].set(n[i].get() + dt));
        }
    }
}

/// Times `phase` ([`Phase::Bind`], [`Phase::Tables`] or [`Phase::Inputs`])
/// until the guard is dropped. One test of the switch where nothing is
/// measured.
#[inline(always)]
pub(crate) fn timed(phase: Phase) -> Timed {
    if !on() {
        return Timed(None);
    }
    timed_slow(phase)
}

#[cold]
#[inline(never)]
fn timed_slow(phase: Phase) -> Timed {
    let i = match phase {
        Phase::Bind => 0,
        Phase::Tables => 1,
        Phase::Inputs => 2,
        _ => return Timed(None),
    };
    Timed(IN_TRANSLATE.get().then(|| (i, ticks())))
}

/// Mixes `v` into `h` (order matters).
#[inline(always)]
fn mix(h: u64, v: u64) -> u64 {
    (h.rotate_left(5) ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

/// A final mix: a slot's term, a key (order does not matter between
/// terms joined by xor, so each is made apart first).
#[inline(always)]
fn fmix(mut k: u64) -> u64 {
    k ^= k >> 33;
    k = k.wrapping_mul(0xff51_afd7_ed55_8ccd);
    k ^= k >> 33;
    k = k.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    k ^ (k >> 33)
}

fn mix_all(h: u64, words: &[u64]) -> u64 {
    words.iter().fold(h, |h, &w| mix(h, w))
}

/// Root parameter slots kept apart; a higher slot shares the last.
const SLOTS: usize = 32;
/// Root constants kept per slot; past them a slot's term is a chain.
const DWORDS: usize = 64;

/// The three keys of what a slot holds: as recorded, with tables by their
/// bytes, by shape.
#[derive(Clone, Copy, Default)]
struct Terms([u64; 3]);

/// A kind's root slots (graphics or compute): each slot's terms.
#[derive(Default)]
struct Roots {
    slots: [Terms; SLOTS],
    /// Root constants as written (made at the first write), and how many of
    /// each slot's were.
    dwords: Vec<[u32; DWORDS]>,
    written: [u8; SLOTS],
}

/// The slot of root parameter `slot`.
fn slot_of(slot: u32) -> usize {
    (slot as usize).min(SLOTS - 1)
}

impl Roots {
    fn clear(&mut self) {
        self.slots = [Terms::default(); SLOTS];
        self.written = [0; SLOTS];
    }

    /// Key `v` of the slots in `mask`.
    fn key(&self, v: usize, mut mask: u32) -> u64 {
        let mut key = 0;
        while mask != 0 {
            let s = mask.trailing_zeros() as usize;
            key ^= self.slots[s].0[v];
            mask &= mask - 1;
        }
        key
    }

    /// Slot `slot` holds what `terms` say (a table or a root view: no
    /// constants).
    fn set(&mut self, slot: u32, terms: [u64; 3]) {
        let s = slot_of(slot);
        self.put(s, terms);
        if s as u32 == slot {
            self.written[s] = 0;
        }
    }

    fn put(&mut self, s: usize, terms: [u64; 3]) {
        let tag = (s as u64 + 1) << 56;
        for (k, &t) in terms.iter().enumerate() {
            self.slots[s].0[k] = fmix(t ^ tag ^ (k as u64) << 48);
        }
    }

    /// Root constants `values` written at `offset` of slot `slot`.
    fn constants(&mut self, slot: u32, offset: u32, values: &[u32]) {
        let s = slot as usize;
        let end = offset as usize + values.len();
        if s >= SLOTS || end > DWORDS {
            // Past what is kept: the slot's term chains the write.
            let s = slot_of(slot);
            let h = values.iter().fold(mix(mix(self.slots[s].0[0], 3), u64::from(offset)), |h, &v| mix(h, u64::from(v)));
            let shape = mix(mix(self.slots[s].0[2], u64::from(offset)), values.len() as u64);
            self.put(s, [h, h, shape]);
            return;
        }
        if self.dwords.is_empty() {
            self.dwords = vec![[0; DWORDS]; SLOTS];
        }
        let written = usize::from(self.written[s]);
        let d = &mut self.dwords[s];
        if written < offset as usize {
            d[written..offset as usize].fill(0);
        }
        d[offset as usize..end].copy_from_slice(values);
        let len = written.max(end);
        let h = d[..len].iter().fold(mix(3, len as u64), |h, &v| mix(h, u64::from(v)));
        self.put(s, [h, h, mix(3, len as u64)]);
        self.written[s] = len as u8;
    }
}

/// A slot that holds no table read now ([`Keys::tables`]).
const NO_TABLE: [u8; 2] = [u8::MAX; 2];

/// A title list's translation so far, as keys ([`Meter`]): kept with its
/// recording between chunks.
#[derive(Default)]
pub(crate) struct Keys {
    whole_exact: u64,
    whole_shape: u64,
    /// Ticks of its translation so far, without this measurement's own.
    list_ticks: u64,
    pipeline: u64,
    /// The root slots of each kind the pipeline is known to take ([`MASKS`]),
    /// and those set since it was bound.
    pipeline_mask: [u32; 2],
    set_since: [u32; 2],
    heaps: u64,
    roots: [Roots; 2],
    /// Per kind and slot, what the table there was by its keys (bytes,
    /// views' bytes: a [`Class`]), or [`NO_TABLE`].
    tables: [[[u8; 2]; SLOTS]; 2],
    /// Vertex buffer slots' terms, and their xor.
    vertex_slots: [Terms; SLOTS],
    vertex: Terms,
    index: Terms,
    /// Targets, viewports, scissors, topology, stencil reference, blend
    /// factor, depth bounds, quad mask: each category's hash as recorded and
    /// by shape, and their xor.
    fixed: [[u64; 2]; 8],
    fixed_all: [u64; 2],
    /// Ticks of state calls since the last draw or dispatch.
    pending: u64,
    /// The tables of the last fills: handle, layout and bytes' hashes. A
    /// table bound again with no fill is the table of the fill at its
    /// address (`crate::tablefill`).
    recent: [(u64, u64, u64, u64); RECENT],
    next_recent: usize,
}

/// Fills a list remembers for tables bound again with no fill.
const RECENT: usize = 32;

impl Keys {
    /// What a reset leaves: nothing but the constants' storage, and the
    /// time counted towards the list after the close before it. Nothing is
    /// made or freed.
    fn reset(&mut self) {
        let mut roots = std::mem::take(&mut self.roots);
        for r in &mut roots {
            r.clear();
        }
        *self = Keys { roots, list_ticks: self.list_ticks, tables: [[NO_TABLE; SLOTS]; 2], ..Keys::default() };
    }
}

/// A recording's [`Keys`], made at its first measured chunk, and the title
/// frame it was begun in.
#[derive(Default)]
pub(crate) struct Running {
    keys: Mutex<Option<Box<Keys>>>,
    frame: AtomicU64,
}

/// Keys given back by recordings gone, for the next ones.
static SPARE: Mutex<Vec<Box<Keys>>> = Mutex::new(Vec::new());
const SPARE_MOST: usize = 256;

impl Running {
    /// The recording is begun now, by the title: its keys are counted in
    /// this frame. Nothing where nothing is measured.
    #[inline]
    pub(crate) fn stamp(&self) {
        if on() {
            self.frame.store(crate::frame::current() + 1, Relaxed);
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(keys) = self.keys.get_mut().unwrap_or_else(|e| e.into_inner()).take() {
            let mut spare = SPARE.lock().unwrap_or_else(|e| e.into_inner());
            if spare.len() < SPARE_MOST {
                spare.push(keys);
            }
        }
    }
}

/// What a key was by the keys seen: new, seen earlier in this frame, or
/// last seen in one of the two frames before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Class {
    New = 0,
    Same = 1,
    Prev = 2,
}

/// What keys are looked up.
#[derive(Clone, Copy)]
#[repr(usize)]
enum Domain {
    DrawExact = 0,
    DrawBytes = 1,
    DrawShape = 2,
    TableBytes = 3,
    TableViews = 4,
    ListExact = 5,
    ListShape = 6,
}
const DOMAINS: usize = 7;

/// By domain: keys, of them same frame and frames before; their ticks, of
/// them same frame and frames before (for tables: the tables' lists' ticks
/// of the draws they were bound for, shared out by their tables' keys).
static COUNTS: [[AtomicU64; 6]; DOMAINS] = [const { [const { AtomicU64::new(0) }; 6] }; DOMAINS];
/// Times a part of the key maps was emptied because it was full of keys
/// of the last frames (the shares are then low).
static FORGOT: AtomicU64 = AtomicU64::new(0);
/// Table binds keyed by handle alone: nothing describes the table, it lies
/// outside the view heap, or it has more records than are hashed.
static UNKEYED: AtomicU64 = AtomicU64::new(0);

const SHARDS: usize = 64;
/// A part forgets keys older than the two frames before once it holds this
/// many; if most are newer it is emptied.
const SHARD_MOST: usize = 8192;
/// A part of the key maps, on a cache line of its own.
#[repr(align(128))]
#[derive(Default)]
struct Shard<T>(Mutex<T>);
static SEEN: std::sync::LazyLock<[Shard<crate::host::FastMap<u64, u64>>; SHARDS]> =
    std::sync::LazyLock::new(|| std::array::from_fn(|_| Shard::default()));

/// `key` of `domain` met in title frame `frame`: what it was ([`Class`]).
/// A thread behind another never takes a key's frame back.
fn look(domain: Domain, key: u64, frame: u64) -> Class {
    let key = fmix(key ^ (domain as u64 + 1).wrapping_mul(0xA24B_AED4_963E_E407));
    let mut seen = SEEN[(key >> 58) as usize % SHARDS].0.lock().unwrap_or_else(|e| e.into_inner());
    if seen.len() >= SHARD_MOST {
        seen.retain(|_, at| *at + 2 >= frame);
        if seen.len() >= SHARD_MOST * 3 / 4 {
            seen.clear();
            FORGOT.fetch_add(1, Relaxed);
        }
    }
    let at = seen.entry(key).or_insert(0);
    let was = *at;
    *at = was.max(frame);
    match was {
        0 => Class::New,
        at if at >= frame => Class::Same,
        at if at + 2 >= frame => Class::Prev,
        _ => Class::New,
    }
}

/// By title pipeline, the root slots of each kind the title has set while
/// it was bound: those its draws are keyed by.
static MASKS: std::sync::LazyLock<[Shard<crate::host::FastMap<u64, [u32; 2]>>; 16]> =
    std::sync::LazyLock::new(|| std::array::from_fn(|_| Shard::default()));

fn masks(pipeline: u64) -> std::sync::MutexGuard<'static, crate::host::FastMap<u64, [u32; 2]>> {
    MASKS[(fmix(pipeline) >> 60) as usize].0.lock().unwrap_or_else(|e| e.into_inner())
}

/// A chunk's measured translation: its recording's [`Keys`] (held), and
/// its counts until it ends.
pub(crate) struct Meter<'a> {
    keys: MutexGuard<'a, Option<Box<Keys>>>,
    began: u64,
    frame: u64,
    phases: [u64; 4],
    measure: u64,
    /// The ticks of the tables' lists at the end of the last draw.
    tables_seen: u64,
    counts: [[u64; 6]; DOMAINS],
}

impl<'a> Meter<'a> {
    /// A chunk of the recording whose keys `running` holds begins.
    pub(crate) fn begin(running: &'a Running) -> Self {
        let _ = base();
        let began = ticks();
        let mut keys = running.keys.lock().unwrap_or_else(|e| e.into_inner());
        if keys.is_none() {
            let spare = SPARE.lock().unwrap_or_else(|e| e.into_inner()).pop();
            *keys = Some(match spare {
                Some(mut k) => {
                    k.list_ticks = 0;
                    k.reset();
                    k
                }
                None => {
                    let mut k = Box::<Keys>::default();
                    k.reset();
                    k
                }
            });
        }
        IN_TRANSLATE.set(true);
        NESTED.with(|n| n.iter().for_each(|c| c.set(0)));
        let frame = match running.frame.load(Relaxed) {
            0 => crate::frame::current(),
            stamped => stamped - 1,
        };
        Meter { keys, began, frame, phases: [0; 4], measure: 0, tables_seen: 0, counts: [[0; 6]; DOMAINS] }
    }

    fn keys(&mut self) -> &mut Keys {
        self.keys.get_or_insert_with(Box::default)
    }

    fn count(&mut self, domain: Domain, key: u64, ticks: u64) -> Class {
        let class = look(domain, key, self.frame);
        let c = &mut self.counts[domain as usize];
        c[0] += 1;
        c[3] += ticks;
        if class != Class::New {
            let k = class as usize;
            c[k] += 1;
            c[k + 3] += ticks;
        }
        class
    }

    /// A state call took `dt` ticks.
    pub(crate) fn state_took(&mut self, dt: u64) {
        self.phases[Phase::State as usize] += dt;
        self.keys().pending += dt;
    }

    /// A call made on the list itself took `dt` ticks.
    pub(crate) fn call_took(&mut self, dt: u64) {
        self.phases[Phase::Call as usize] += dt;
    }

    /// Words of any call, into the list's key as recorded; `op` alone into
    /// its key by shape (a draw adds its own key there, [`Meter::drawn`]).
    pub(crate) fn words(&mut self, op: u64, words: &[u64]) {
        let k = self.keys();
        k.whole_exact = mix_all(mix(k.whole_exact, op), words);
        k.whole_shape = mix(k.whole_shape, op);
    }

    /// A call whose words name memory of this list alone (an upload block, a
    /// snapshot): its op alone in the keys.
    pub(crate) fn unique(&mut self, op: u64) {
        let k = self.keys();
        k.whole_exact = mix(k.whole_exact, op);
        k.whole_shape = mix(k.whole_shape, op);
    }

    /// The slots set while the pipeline bound now was are learned as its
    /// own.
    fn learn(k: &mut Keys) {
        if k.pipeline != 0 && k.set_since != [0; 2] {
            let mut masks = masks(k.pipeline);
            let m = masks.entry(k.pipeline).or_default();
            m[0] |= k.set_since[0];
            m[1] |= k.set_since[1];
            k.pipeline_mask = *m;
        }
    }

    pub(crate) fn pipeline(&mut self, pipeline: u64) {
        let k = self.keys();
        if k.pipeline == pipeline {
            return;
        }
        Self::learn(k);
        k.pipeline = pipeline;
        k.set_since = [0; 2];
        k.pipeline_mask = if pipeline == 0 { [0; 2] } else { masks(pipeline).get(&pipeline).copied().unwrap_or_default() };
    }

    pub(crate) fn heaps(&mut self, items: &[u64]) {
        self.keys().heaps = mix_all(7, items);
    }

    /// Root slot `slot` of a kind is set: noted for its pipeline, and what
    /// table it held is gone.
    fn slot_set(k: &mut Keys, compute: bool, slot: u32) {
        let s = slot_of(slot);
        k.set_since[usize::from(compute)] |= 1 << s;
        k.tables[usize::from(compute)][s] = NO_TABLE;
    }

    /// The layout and bytes' hashes of the fill this list made last at
    /// `handle`, if it is among the last few.
    pub(crate) fn recent(&mut self, handle: u64) -> Option<(u64, (u64, u64))> {
        self.keys().recent.iter().find(|r| r.0 == handle && handle != 0).map(|&(_, layout, a, v)| (layout, (a, v)))
    }

    /// A table bound at `slot`: `handle` and the layout of its fill, and the
    /// hashes of its records' bytes (all of them, and those of its shader
    /// and unordered views alone) where they could be read; counted among
    /// the table binds if `read` now (not a table bound again, which is
    /// what it was in this list already).
    pub(crate) fn table(
        &mut self, compute: bool, slot: u32, handle: u64, layout: u64, bytes: Option<(u64, u64)>, read: bool,
    ) {
        let exact = mix(mix(1, handle), layout);
        let (all, views) = bytes.map_or((exact, exact), |(all, views)| (mix(mix(2, layout), all), mix(mix(2, layout), views)));
        let k = self.keys();
        Self::slot_set(k, compute, slot);
        k.roots[usize::from(compute)].set(slot, [exact, all, views]);
        let classes = match bytes {
            None => {
                UNKEYED.fetch_add(1, Relaxed);
                NO_TABLE
            }
            Some(_) if !read => [Class::Same as u8; 2],
            Some((a, v)) => {
                if layout != 0 {
                    k.recent[k.next_recent % RECENT] = (handle, layout, a, v);
                    k.next_recent += 1;
                }
                let a = self.count(Domain::TableBytes, mix(layout, a), 0);
                let v = self.count(Domain::TableViews, mix(layout, v), 0);
                [a as u8, v as u8]
            }
        };
        self.keys().tables[usize::from(compute)][slot_of(slot)] = classes;
    }

    /// A root view at `slot`.
    pub(crate) fn root_view(&mut self, compute: bool, slot: u32, address: u64, size: u64) {
        let exact = mix(mix(4, address), size);
        let k = self.keys();
        Self::slot_set(k, compute, slot);
        k.roots[usize::from(compute)].set(slot, [exact, exact, mix(4, size)]);
    }

    pub(crate) fn constants(&mut self, compute: bool, slot: u32, offset: u32, values: &[u32]) {
        let k = self.keys();
        Self::slot_set(k, compute, slot);
        k.roots[usize::from(compute)].constants(slot, offset, values);
    }

    /// Vertex buffer views from `start` (each: address, then size and
    /// stride), or `count` of them cleared (no views).
    pub(crate) fn vertex_buffers(&mut self, start: u32, count: u32, views: &[u64]) {
        let k = self.keys();
        for i in 0..count as usize {
            let s = (start as usize + i).min(SLOTS - 1);
            let terms = match views.get(2 * i..2 * i + 2) {
                Some(view) => {
                    let exact = mix_all(mix(5, s as u64), view);
                    [exact, exact, mix(mix(5, s as u64), view[1])]
                }
                None => [0; 3],
            };
            for (v, &t) in terms.iter().enumerate() {
                let term = if t == 0 { 0 } else { fmix(t ^ (v as u64) << 48) };
                k.vertex.0[v] ^= k.vertex_slots[s].0[v] ^ term;
                k.vertex_slots[s].0[v] = term;
            }
        }
    }

    /// An index buffer view (address, then size and format), or none.
    pub(crate) fn index_buffer(&mut self, view: &[u64]) {
        let exact = mix_all(6, view);
        let shape = mix(6, view.get(1).copied().unwrap_or(0));
        self.keys().index = Terms([exact, exact, shape]);
    }

    /// Fixed state of category `which` (0 targets, 1 viewports, 2 scissors,
    /// 3 topology, 4 stencil reference, 5 blend factor, 6 depth bounds, 7
    /// quad mask) set to `words`, and by shape to `shape`.
    pub(crate) fn fixed(&mut self, which: usize, words: &[u64], shape: &[u64]) {
        let k = self.keys();
        let which = which & 7;
        let terms = [fmix(mix_all(which as u64 + 8, words)), fmix(mix_all(which as u64 + 8, shape))];
        for v in 0..2 {
            k.fixed_all[v] ^= k.fixed[which][v] ^ terms[v];
            k.fixed[which][v] = terms[v];
        }
    }

    /// A draw or dispatch `op` with `args` (by shape: `shape_args`), which
    /// took `dt` ticks (with the state calls before it): its keys looked up
    /// and counted, its time by what they were; and the tables' lists' time
    /// in it by what its tables were. An indirect call (`kind` none) is
    /// taken as of the kind whose slots its pipeline takes.
    pub(crate) fn drawn(&mut self, op: u64, args: &[u64], shape_args: &[u64], kind: Option<bool>, indexed: bool, dt: u64) {
        let measured = ticks();
        self.phases[Phase::Draw as usize] += dt;
        let tables_now = NESTED.with(|n| n[1].get());
        let tables_dt = tables_now.wrapping_sub(self.tables_seen);
        self.tables_seen = tables_now;
        let k = self.keys();
        let ticks_all = dt + std::mem::take(&mut k.pending);
        let masks = [k.pipeline_mask[0] | k.set_since[0], k.pipeline_mask[1] | k.set_since[1]];
        let (graphics, compute) = match kind {
            Some(compute) => (!compute, compute),
            None => match (masks[0] != 0, masks[1] != 0) {
                (true, false) => (true, false),
                (false, true) => (false, true),
                _ => (true, true),
            },
        };
        let head = mix(mix(mix(9, op), k.pipeline), k.heaps);
        let mut keys = [mix_all(head, args), mix_all(head, args), mix_all(head, shape_args)];
        for (v, key) in keys.iter_mut().enumerate() {
            if graphics {
                *key ^= k.roots[0].key(v, masks[0]) ^ k.vertex.0[v] ^ k.fixed_all[usize::from(v == 2)];
                if indexed {
                    *key ^= k.index.0[v];
                }
            }
            if compute {
                *key ^= k.roots[1].key(v, masks[1]).rotate_left(1);
            }
        }
        // The draw's tables, by what their keys were: the tables' lists'
        // time shared out among them.
        let mut tables = [[0u64; 3]; 2];
        for (kind, used) in [(0, graphics), (1, compute)] {
            if !used {
                continue;
            }
            let mut mask = masks[kind];
            while mask != 0 {
                let s = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                let classes = k.tables[kind][s];
                if classes != NO_TABLE {
                    for (v, &c) in classes.iter().enumerate() {
                        tables[v][usize::from(c.min(2))] += 1;
                    }
                }
            }
        }
        k.whole_shape = mix(k.whole_shape, keys[2]);
        self.count(Domain::DrawExact, keys[0], ticks_all);
        self.count(Domain::DrawBytes, keys[1], ticks_all);
        self.count(Domain::DrawShape, keys[2], ticks_all);
        for (domain, t) in [(Domain::TableBytes, tables[0]), (Domain::TableViews, tables[1])] {
            let n: u64 = t.iter().sum();
            let c = &mut self.counts[domain as usize];
            c[3] += tables_dt;
            if n != 0 {
                let part = |hits: u64| (u128::from(tables_dt) * u128::from(hits) / u128::from(n)) as u64;
                c[4] += part(t[Class::Same as usize]);
                c[5] += part(t[Class::Prev as usize]);
            }
        }
        self.measure += ticks().wrapping_sub(measured);
    }

    /// The list was reset: its keys begin again.
    pub(crate) fn reset(&mut self) {
        let k = self.keys();
        Self::learn(k);
        k.reset();
    }

    /// The list was closed: its keys looked up and counted, with the time
    /// of all its translation.
    pub(crate) fn closed(&mut self) {
        let measured = ticks();
        let so_far = measured.wrapping_sub(self.began).wrapping_sub(self.measure);
        let k = self.keys();
        Self::learn(k);
        let list_ticks = k.list_ticks.wrapping_add(so_far);
        let (exact, shape) = (k.whole_exact, k.whole_shape);
        // Its chunks before this one are counted; this one up to here. What
        // follows in this chunk is the next list's.
        k.list_ticks = 0u64.wrapping_sub(so_far);
        self.count(Domain::ListExact, exact, list_ticks);
        self.count(Domain::ListShape, shape, list_ticks);
        self.measure += ticks().wrapping_sub(measured);
    }

    /// Ticks of this measurement's own work.
    pub(crate) fn own(&mut self, dt: u64) {
        self.measure += dt;
    }
}

impl Drop for Meter<'_> {
    fn drop(&mut self) {
        let now = ticks();
        let total = now.wrapping_sub(self.began);
        let net = total.wrapping_sub(self.measure);
        if let Some(k) = self.keys.as_deref_mut() {
            k.list_ticks = k.list_ticks.wrapping_add(net);
        }
        IN_TRANSLATE.set(false);
        let nested = NESTED.with(|n| [n[0].get(), n[1].get(), n[2].get()]);
        PHASE_TICKS[Phase::Translate as usize].fetch_add(total, Relaxed);
        for (i, &v) in self.phases.iter().enumerate().skip(1) {
            if v != 0 {
                PHASE_TICKS[i].fetch_add(v, Relaxed);
            }
        }
        for (i, v) in nested.into_iter().enumerate() {
            if v != 0 {
                PHASE_TICKS[Phase::Bind as usize + i].fetch_add(v, Relaxed);
            }
        }
        PHASE_TICKS[Phase::Measure as usize].fetch_add(self.measure, Relaxed);
        CHUNKS.fetch_add(1, Relaxed);
        for (total, mine) in COUNTS.iter().zip(&self.counts) {
            for (t, &m) in total.iter().zip(mine) {
                if m != 0 {
                    t.fetch_add(m, Relaxed);
                }
            }
        }
    }
}

/// Records hashed of one table at most; a larger table is unkeyed.
const TABLE_MOST: u32 = 4096;

/// The hashes of a persistent table's bytes, by its index, with the count
/// of its writes they were made at (`crate::tablefill::writes`).
static PERSISTENT: std::sync::LazyLock<Shard<crate::host::FastMap<u32, (u64, (u64, u64))>>> =
    std::sync::LazyLock::new(Shard::default);

/// The records' bytes of the table at `handle` in the view heap `heap`
/// (the layout of its fill, or none: a persistent table's, if it is one):
/// a hash of all of them, and one of its shader and unordered views' alone
/// (constant buffer views left out), each with its count of records. None
/// where nothing describes the table, it does not lie whole in the heap or
/// it has more than [`TABLE_MOST`] records. A persistent table's are made
/// again only once it was written.
pub(crate) fn table_bytes(heap: usize, handle: u64, layout: u64) -> Option<(u64, u64)> {
    use crate::tablefill::Described;
    // (The decoder's corpus of a replay build is not given calls of ours.)
    if heap == 0 || handle == 0 || cfg!(feature = "replay") {
        return None;
    }
    let heap = crate::descriptor::heap(heap as crate::object::This);
    heap.index(handle)?;
    let room = u32::try_from(heap.end().saturating_sub(handle) / 32).unwrap_or(u32::MAX);
    let described = if layout != 0 { Described::Transient(layout) } else { crate::tablefill::unfilled(handle) };
    let Described::Persistent(i) = described else {
        return hash_records(described, handle, room);
    };
    let writes = crate::tablefill::writes(i);
    if let Some(&(at, hashes)) = PERSISTENT.0.lock().unwrap_or_else(|e| e.into_inner()).get(&i)
        && at == writes
    {
        return Some(hashes);
    }
    let hashes = hash_records(described, handle, room)?;
    PERSISTENT.0.lock().unwrap_or_else(|e| e.into_inner()).insert(i, (writes, hashes));
    Some(hashes)
}

fn hash_records(described: crate::tablefill::Described, handle: u64, room: u32) -> Option<(u64, u64)> {
    use crate::tablefill::{CBV, CLASS_SHIFT, INDEX};
    thread_local! {
        static ENTRIES: std::cell::RefCell<(Vec<u32>, Vec<u8>)> =
            const { std::cell::RefCell::new((Vec::new(), Vec::new())) };
    }
    ENTRIES.with_borrow_mut(|(entries, class)| {
        entries.clear();
        let slots = crate::tablefill::entries(described, entries)?;
        if slots > room || slots > TABLE_MOST {
            return None;
        }
        class.clear();
        class.resize(slots as usize, u8::MAX);
        for &e in entries.iter() {
            if let Some(c) = class.get_mut((e & INDEX) as usize) {
                *c = (e >> CLASS_SHIFT) as u8;
            }
        }
        let mut all = mix(11, u64::from(slots));
        let mut views = all;
        for (i, &c) in class.iter().enumerate() {
            let record = crate::descriptor::read_record::<8>(handle + i as u64 * 32);
            let words: [u64; 4] = std::array::from_fn(|k| u64::from(record[2 * k]) | u64::from(record[2 * k + 1]) << 32);
            all = mix_all(mix(all, i as u64), &words);
            if c != CBV as u8 {
                views = mix_all(mix(views, i as u64 | u64::from(c) << 32), &words);
            }
        }
        Some((all, views))
    })
}

/// With the card's time asked for, behind the frame line: per frame, the
/// translators' time by phase, and how many draws, table binds and lists
/// (and how much of the time of draws, tables' lists and lists) had keys
/// seen in their frame already or in the two before.
pub(crate) fn line(frames: f64) {
    if !on() || frames <= 0.0 {
        return;
    }
    let c: [[u64; 6]; DOMAINS] = std::array::from_fn(|d| std::array::from_fn(|i| COUNTS[d][i].swap(0, Relaxed)));
    let p: [u64; PHASES] = std::array::from_fn(|i| PHASE_TICKS[i].swap(0, Relaxed));
    let chunks = CHUNKS.swap(0, Relaxed);
    if chunks == 0 {
        return;
    }
    let (at, t0) = *base();
    let elapsed_ms = at.elapsed().as_secs_f64() * 1000.0;
    let per_ms = if elapsed_ms > 0.0 { ticks().wrapping_sub(t0) as f64 / elapsed_ms } else { 0.0 };
    if per_ms <= 0.0 {
        return;
    }
    let ms = |t: u64| t as f64 / per_ms / frames;
    let phase = |ph: Phase| ms(p[ph as usize]);
    let share = |a: u64, b: u64| if b == 0 { 0.0 } else { 100.0 * a as f64 / b as f64 };
    let keyed = |d: Domain, timed: &str| {
        let v = &c[d as usize];
        let n = v[0] as f64 / frames;
        format!(
            "{n:.0}: {:.1} % seen in the 2 frames before, {:.1} % earlier in their frame; of {timed} {:.2} ms, {:.1} % \
             and {:.1} %",
            share(v[2], v[0]),
            share(v[1], v[0]),
            ms(v[3]),
            share(v[5], v[3]),
            share(v[4], v[3]),
        )
    };
    let draw = phase(Phase::Draw);
    let bind = phase(Phase::Bind);
    let inputs = phase(Phase::Inputs);
    let (bytes, views) = (&c[Domain::TableBytes as usize], &c[Domain::TableViews as usize]);
    tracing::info!(
        "translations between frames (LARP_CARD_TIMES), per frame over {frames:.0} frames: the translators' time \
         {:.2} ms (summed over threads) in {:.0} chunks: state calls {:.2}, draws and dispatches {draw:.2} (of it \
         bind {bind:.2}, and of that the tables' lists {:.2}; vertex and index buffers and targets {inputs:.2}; the \
         rest, the driver's draw and what follows {:.2}), calls on the list (barriers, copies, clears, reset, close) \
         {:.2}, this measurement's own {:.2}, the rest of the loop {:.2}; a cache of the tables' lists kept across \
         frames could save at most {:.2} core-ms a frame keyed by the tables' bytes, {:.2} keyed by their views' \
         bytes alone (constant buffer views resolved again), and one within a frame {:.2} and {:.2} more; draws and \
         dispatches keyed as recorded {}; keyed with tables by their bytes {}; keyed by shape (tables by their views' \
         bytes, without constant buffer views, root view addresses, root constants' values, buffer addresses, \
         indirect arguments' buffers, targets' resources) {}; table binds by their bytes {}, by their views' bytes \
         alone {}, {:.1} unkeyed (keyed by handle); title lists as recorded {}, by shape {}; key maps emptied full {}",
        phase(Phase::Translate),
        chunks as f64 / frames,
        phase(Phase::State),
        phase(Phase::Tables),
        (draw - bind - inputs).max(0.0),
        phase(Phase::Call),
        phase(Phase::Measure),
        (phase(Phase::Translate) - phase(Phase::State) - draw - phase(Phase::Call) - phase(Phase::Measure)).max(0.0),
        ms(bytes[5]),
        ms(views[5]),
        ms(bytes[4]),
        ms(views[4]),
        keyed(Domain::DrawExact, "their"),
        keyed(Domain::DrawBytes, "their"),
        keyed(Domain::DrawShape, "their"),
        keyed(Domain::TableBytes, "the tables' lists'"),
        keyed(Domain::TableViews, "the tables' lists'"),
        UNKEYED.swap(0, Relaxed) as f64 / frames,
        keyed(Domain::ListExact, "their"),
        keyed(Domain::ListShape, "their"),
        FORGOT.swap(0, Relaxed),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_new_then_same_then_from_the_frames_before_then_new() {
        let key = 0x1234_5678_9abc_def0;
        assert_eq!(look(Domain::DrawShape, key, 100), Class::New);
        assert_eq!(look(Domain::DrawShape, key, 100), Class::Same);
        assert_eq!(look(Domain::DrawShape, key, 101), Class::Prev);
        // A thread behind: the same frame for it, and the newer stamp kept.
        assert_eq!(look(Domain::DrawShape, key, 100), Class::Same);
        assert_eq!(look(Domain::DrawShape, key, 103), Class::Prev);
        assert_eq!(look(Domain::DrawShape, key, 106), Class::New);
        // Another domain keeps its own.
        assert_eq!(look(Domain::DrawExact, key, 106), Class::New);
    }

    #[test]
    fn slot_keys_replace_and_only_the_slots_asked_for_count() {
        let mut a = Roots::default();
        let mut b = Roots::default();
        a.set(1, [1, 2, 3]);
        a.set(2, [4, 5, 6]);
        b.set(2, [4, 5, 6]);
        b.set(1, [9, 9, 9]);
        b.set(1, [1, 2, 3]);
        let all = u32::MAX;
        assert_eq!(a.key(0, all), b.key(0, all));
        a.constants(3, 0, &[1, 2]);
        a.constants(3, 2, &[3]);
        b.constants(3, 0, &[1, 2, 3]);
        assert_eq!(a.key(0, all), b.key(0, all));
        b.constants(3, 1, &[7]);
        assert_ne!(a.key(0, all), b.key(0, all));
        // By shape, values are left out.
        assert_eq!(a.key(2, all), b.key(2, all));
        // A slot left out of the mask does not count.
        b.set(5, [7, 7, 7]);
        assert_eq!(a.key(1, 0b110), b.key(1, 0b110));
        assert_ne!(a.key(1, all), b.key(1, all));
    }
}
