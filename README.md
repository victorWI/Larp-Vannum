# Larp-Vannum

A personal fork of [VODKA](https://github.com/skuza-oss/vodka) tuned for one PC: Radeon RX 6650 XT (8 GB), Ryzen 7 5800X, 32 GB RAM, 1080p.

It needs your own copy of the game. This repository holds no game files.

## What is different from VODKA 0.7.7

| Change | Where | State |
|---|---|---|
| **Steady texture pool**: streamed textures are held at one limit for the whole run, as LarpCity does, instead of growing until the card is full (`LARP_STREAM_STEADY`) | `crates/larp-gpu/src/pager.rs`, `cardmem.rs` | Not yet tried in the game |
| **Video memory priorities**: Windows is told what to move out first and last. LarpCity's idea, taken from vodka-rdna (`LARP_RESIDENCY_PRIORITY`) | `crates/larp-gpu/src/residency_priority.rs` | Not yet tried in the game |
| **Measuring run**: `MEASURE-ON.cmd`, then `scripts/measure_report.py` ranks what the card's time goes to, by readable shader names | `apps/larp/src/preset.rs`, `package/shader-names.tsv` | New |
| **Logs** of the last two games in `logs`, from any launcher | `apps/larp/src/preset.rs` | New |
| **F12 reload key**: empties cached textures and streams them again without a restart | `crates/larp-gpu/src/cardmem.rs`, `mips.rs`, `host.rs`, `larp-hle/.../gameinput.rs` | Logic tested, not yet tried in the game |
| **Preset file** `vannum.ini`, read by the program itself, so it works from any launcher | `apps/larp/src/preset.rs` | New |
| **First-run settings** taken from what runs steadily on this PC | `package/vannum-settings.ini` | New |
| **Own launcher**: own name, icon and data folder; never replaces itself with a VODKA release | `launcher/` | New |
| **Americas Launcher**: can be linked as a custom runner | `scripts/package-vannum.ps1` | New |

## Plan

1. Measure: the same 20-minute route with LarpCity, VODKA and Vannum.
2. Try tiled memory sharing on the RX 6650 XT (`LARP_ALIAS_TILED` in `vannum.ini`).
3. Bring over from [vodka-rdna](https://github.com/VGLALALA/vodka-rdna): the clean-up after a paging stall, and the smarter texture trimming.
4. Cheaper ray tracing: use the game's own 1/4 and 1/8 ray shadow shaders, then shorter light and reflection rays.

## Getting a build

Every push builds a Windows version: **Actions → Build Windows → newest run → Artifacts**. Unpack it and read `START-HERE.txt`.

## Credits and license

Built on VODKA by skuza and its contributors, which is built on larp and LarpCity. Memory work from LarpCity, jaxe and vodka-rdna (VGLALALA) is named where it is used. The full history of who made what is in [CHANGELOG.md](CHANGELOG.md) and in the source comments. [VODKA's own README](docs/VODKA-README.md) is kept.

GPL-3.0-or-later, like everything it is built on. Anyone who is given a build must also be able to get this source.
