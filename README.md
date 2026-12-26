# Larp-Vannum

A personal fork of [VODKA](https://github.com/skuza-oss/vodka) tuned for one PC: Radeon RX 6650 XT (8 GB), Ryzen 7 5800X, 32 GB RAM, 1080p.

It needs your own copy of the game. This repository holds no game files.

## Install

1. Download **[Vannum-Setup.exe](https://github.com/victorWI/Larp-Vannum/releases/latest/download/Vannum-Setup.exe)** and run it. Windows may say it does not know the app, because the file is not signed: **More info → Run anyway**.
2. Vannum opens. Choose your game folder and press **Prepare** or **Play**. It first downloads the Direct3D, FSR and controller files it needs. The first start builds shaders for 10 to 25 minutes.

Updating is the same: download it again and run it over the old one. Saves and settings stay.

For **Americas Launcher**, add a custom runner and, under "Already have it?", pick the folder Vannum was installed in (normally `%LOCALAPPDATA%\Larp-Vannum`).

## Tuning: what to send

1. Start menu → **Vannum - measuring on**.
2. Play normally for at least 30 minutes. Then stand still for one minute in each of these, in this order: a busy street by day, a quiet place outdoors, a street with lamps at night, inside a building. Then drive fast for two minutes, and close the game. For a slow place, stand still there and press **F12**: the light test takes about four minutes.
3. Start menu → **Vannum - collect logs**. Send `vannum-logs.zip` from the desktop. It holds no Windows user name and nothing is uploaded by itself.
4. Start menu → **Vannum - measuring off**.

## What is different from VODKA 0.9.0

| Change | Where | State |
|---|---|---|
| **Steady texture pool**: streamed textures are held at one limit for the whole run, as LarpCity does, instead of growing until the card is full (`LARP_STREAM_STEADY`) | `crates/larp-gpu/src/pager.rs`, `cardmem.rs` | Not yet tried in the game |
| **Video memory priorities**: Windows is told what to move out first and last. LarpCity's idea, taken from vodka-rdna (`LARP_RESIDENCY_PRIORITY`) | `crates/larp-gpu/src/residency_priority.rs` | Not yet tried in the game |
| **Measuring run**: `MEASURE-ON.cmd`, then `scripts/measure_report.py` ranks what the card's time goes to, by readable shader names | `apps/larp/src/preset.rs`, `package/shader-names.tsv` | New |
| **Logs** of the last two games in `logs`, from any launcher | `apps/larp/src/preset.rs` | New |
| **F12 reload key**: empties cached textures and streams them again without a restart | `crates/larp-gpu/src/cardmem.rs`, `mips.rs`, `host.rs`, `larp-hle/.../gameinput.rs` | Logic tested, not yet tried in the game |
| **Preset file** `vannum.ini`, read by the program itself, so it works from any launcher | `apps/larp/src/preset.rs` | New |
| **First-run settings** taken from what runs steadily on this PC | `package/vannum-settings.ini` | New |
| **Own launcher**: own look, name, icon and data folder; never replaces itself with a VODKA release | `launcher/` (look: `src/vannum.css`, `src/brand.ts`) | New |
| **Launcher redesign**: top bar, a Play home with your PC's parts and what matters most on them, Settings by goal (Smoothness, Video memory, Picture, Camera & effects, Screen, Vannum lab) with a video memory bar that previews choices, rows ordered by their effect on your own parts with explanations in hover cards, F10 > Vannum switches in the launcher, a save backup folder and a test-run page | `launcher/src/vannum/` (Settings: `goals.ts`), `launcher/src-tauri/src/vannum.rs`, `save_import/extra.rs` | New in 0.5.11, Settings rebuilt in 0.5.12. The new parts are English only for now |
| **Headlight shadows**: 16-bit depth targets get the depth bias of a 16-bit format, not of a 24-bit one (`LARP_D16_BIAS`). Ported from [larp-more-better](https://github.com/larp-more-better/larp-more-better) | `crates/larp-gpu/src/pipeline/host.rs` | New in 0.5.11, on |
| **Uploads in line**: the frame's small copies go on the graphics queue, so it no longer waits for a copy queue (`LARP_UPLOADS_IN_LINE`) | `crates/larp-gpu/src/host.rs`, `queues.rs` | Off. It took away the 3.9 ms wait, but the copies themselves take 8.1 ms on the graphics queue of an RX 6650 XT: frames 6 ms longer at equal draws |
| **No ray tracing before its scene exists**: the first world frames trace nothing until the card has finished the first scene builds, against a GPU hang on RX 6000 | `crates/larp-gpu/src/rt.rs` (`FirstTops`) | New, seen twice on this PC before it |
| **Automatic draw distance**: goes down in steps under 30 fps and comes back with room to spare (`LARP_AUTO_DETAIL`) | `crates/larp-hle/src/settings/autodetail.rs` | Beta. Not the render resolution: one change of that stood still for 2.3 s here |
| **Spread ray tracing updates**: skinned shapes are updated every second frame, half each frame (`LARP_RT_SPREAD_UPDATES`) | `crates/larp-gpu/src/rtspread.rs` | Beta. Not updating the top level in place: D3D12 forbids it when the list of objects changes, and RDNA 2 hangs on a broken one |
| **A/B test in a measuring run** (`LARP_AB_TEST`): four turns, smooth frame pacing on/off × 8/12 translators, each with how even the frames were (p95, p99, jitter, zigzag, hitches); read by `scripts/ab_report.py` | `crates/larp-gpu/src/abtest.rs` | New in 0.5.11 |
| **Light test**, F12 in a measuring run: the programs of bounced light in each way they can be built, by turns | `crates/larp-hle/src/settings/sweep.rs`, `crates/larp-gpu/src/pipeline/sorts.rs`, `crates/larp-shader/src/emit/recipe.rs` | New |
| **Direct writes**: the fed heap in card memory the processor writes to, VODKA's own (`LARP_HEAP_DIRECT`). Level 2 is ours: a write is checked against its own 256 bytes, not the 64 KiB around it, and not held back between a submission's cut and its execution | `crates/larp-gpu/src/heapfeed/direct.rs` | Level 1 took 1.6 ms of standing still off a frame on an RX 6650 XT. Level 2 took 0.36 ms of waits off in 0.5.7, too little to show in the frame: off again until pictures show it draws right. Does nothing before Windows 11 24H2. VODKA's other way, one program for all copies (`LARP_HEAP_SCATTER`), took 6 ms a frame here |
| **Whole buffers written directly** (`LARP_OBJECT_DIRECT`), VODKA's own | `crates/larp-gpu/src/shadow/objdirect.rs` | Off. Gained nothing in 0.5.7's measuring run, and cars vanished while it was switched |
| **Vannum tab in F10**: every change of ours as a switch in VODKA's menu, saved in `vannum-choices.ini` beside the program | `crates/larp-hle/src/settings/menu/catalog.rs`, `view.rs`, `change.rs`, `crates/larp-gpu/src/vannum.rs` | Moved into VODKA 0.8.1's new menu in 0.5.10 |
| **Tiled memory sharing** on Radeon (`LARP_ALIAS_TILED`), VODKA's own | `package/vannum.ini` | Off, to be tested alone |
| **Installer** and a release for every new `VANNUM_VERSION` | `scripts/vannum-setup.nsi`, `.github/workflows/build.yml` | New |
| **More RAM for unpacked game data**: 1 GB instead of 512 MB | `package/vannum.ini` (`LARP_INFLATE_CACHE_MB`) | Not yet tried in the game |
| **Americas Launcher**: can be linked as a custom runner | `scripts/package-vannum.ps1` | New |

## Plan

1. Measure: the same 20-minute route with LarpCity, VODKA and Vannum.
2. Bounced light: solved in 0.5.6. `IrradianceCache_Shade` and the four that go with it took 18 ms a frame in a street with many lamps and take 1.1 ms built with less kept in registers (`LARP_LIGHT_PROGRAMS`). Open: which other heavy programs gain, which F12 in a measuring run tests.
3. Bring over from [vodka-rdna](https://github.com/VGLALALA/vodka-rdna): the clean-up after a paging stall, and the smarter texture trimming.
4. Cheaper ray tracing: use the game's own 1/4 and 1/8 ray shadow shaders, then shorter light and reflection rays.

## Building

Every push to `main` builds and checks a Windows version on GitHub. Raising `VANNUM_VERSION` also publishes it under Releases, with `package/RELEASE-NOTES.md` as its text.

## Credits and license

Built on VODKA by skuza and its contributors, which is built on larp and LarpCity. Memory work from LarpCity, jaxe and vodka-rdna (VGLALALA) is named where it is used. The headlight shadow fix comes from larp-more-better. The launcher started as VODKA's launcher and keeps its code and translations under the same license. The full history of who made what is in [CHANGELOG.md](CHANGELOG.md) and in the source comments. [VODKA's own README](docs/VODKA-README.md) is kept.

GPL-3.0-or-later, like everything it is built on. Anyone who is given a build must also be able to get this source.
