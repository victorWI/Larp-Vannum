# Profile-guided optimisation

The layer is CPU-bound, so a release can be optimised for what the tester's play actually runs:
an instrumented build counts it, and the next release is compiled with those counts
(`-C profile-use`). The counts are only merged on GitHub, with the `llvm-profdata` of the
toolchain that builds (`rust-toolchain.toml`): a raw profile cannot be read by another LLVM.

## The loop

1. **Instrumented build.** Actions > Build Windows > Run workflow, on the commit the next release
   will be built from (usually `main`), with "instrumented" ticked:

   ```sh
   gh workflow run build.yml --repo victorWI/Larp-Vannum --ref main -f instrumented=true
   ```

   It is always fully optimised, so it takes as long as a release build. It is published as the
   pre-release `v<version>-profile` (`Vannum-Setup-profile.exe`, `larp-vannum-win64-profile.zip`),
   never the latest and never in place of `v<version>`. Running it again replaces it.

2. **The tester** follows that release's notes: measuring off, install it over Vannum, play about
   ten minutes as usual (the F9 panel says "profile build"; it is slow), close the game, collect
   logs, install the normal release again. The zip holds `profile-<date>-vodka-<n>_0.profraw`.

3. **Hand the counts to CI.** Either commit them to `pgo/` in the repository, named
   `<fingerprint>-<file>.profraw` (the simplest; a few MB each), or put them in the `pgo-data`
   release as below. The build uses both.

   For the release, make it once:

   ```sh
   gh release create pgo-data --repo victorWI/Larp-Vannum --prerelease --latest=false \
     --title "PGO play counts (not a release)" --notes "Raw profiles for build.yml, see scripts/PGO.md."
   ```

   Then for each zip, put the profile build's fingerprint (the last line of its release notes,
   also its asset `profile-fingerprint.txt`) in front of each `.profraw` name, and upload them:

   ```sh
   fp=$(gh release download v<version>-profile --repo victorWI/Larp-Vannum -p profile-fingerprint.txt -O -)
   for f in profile-*.profraw; do mv "$f" "$fp-$f"; done
   gh release upload pgo-data --repo victorWI/Larp-Vannum "$fp"-profile-*.profraw
   ```

   The fingerprint is a hash of `rustc -vV` and `Cargo.lock`: both go into every symbol name, so
   counts fit only a build with the same two. The release build computes its own and uses only
   the files that start with it; the others are left out under a warning.

4. **Release.** A push to `main`, or a build started by hand with "full", merges all `.profraw`
   assets of `pgo-data` and builds with `-PgoProfdata`. With no `pgo-data` release, or no
   `.profraw` in it, the build is exactly as before. Quick builds never use a profile.

## What the build log says

- Step "Profile from play": the SHA-256 of each raw file and of the merged `vodka.profdata`, also
  in the run's summary; or that there was no profile.
- Step "Build and pack": `Verified PGO profile with <toolchain> (<n> functions).` and
  `Runtime build inputs: {..."pgoProfdataSha256":"..."}`, the same hash.

## Old counts

Counts fit the toolchain and `Cargo.lock` they came from (the fingerprint, step 3): after either
changes, the release leaves the old files out under a warning, so profile again. Within one
fingerprint, counts fit the code they came from. Functions changed since are compiled without them; rustc says
so with warnings (`function control flow change detected`), which never fail the build. Profile
again after large changes to the hot paths, and always after a toolchain update: counts from a
build of another toolchain cannot be read, so the merge leaves them out, and if none are left the
release is built without a profile under a warning. Remove old files with
`gh release delete-asset pgo-data <name> --yes`; delete `pgo-data` to stop using profiles.

Counts are written only where the game folder's path has a short (8.3) form, or is plain ASCII.
Where neither holds, F9 says "counts NOT saved, see log": move the game to a plain path.

To see the gain, compare a test run of the release before with the one after, ideally with no
other change between them.

## How the instrumented build works

`build-release.ps1 -ProfileGenerate` (or `package-vannum.ps1 -ProfileGenerate`) adds
`-C profile-generate --cfg vannum_pgo` to `RUSTFLAGS`. Not a Cargo feature: features change the
crate's `-C metadata` and so every symbol name, and no count would fit the release. `RUSTFLAGS`
are kept out of `-C metadata`, as the usual PGO flow (generate, then use) needs.

`preset::count_profile` names the file `logs\vodka-%m.profraw` beside the executable (`%m`: every
start of that build adds to one file; the folder by its short 8.3 name if it has letters other
than ASCII) and writes it every 30 seconds, starting the counts again after each write. The
game ends with `ExitProcess` or `TerminateProcess`, which skip the runtime's own write at exit,
so `larp_hle` lifecycle calls a last write first (`on_end_write_counts`); that write keeps the
lock, so the process never ends halfway through one (a cut-short file would refuse every later
write). `LLVM_PROFILE_FILE` cannot be used: the runtime reads it before `main`. If no file name
could be made, the F9 panel says "counts NOT saved". `collect-logs.ps1` first moves the files to
`logs\profile-sent`, then zips them from there, so the next zip has only newer counts.

A local build works the same way: `.\scripts\package-vannum.ps1 -ProfileGenerate`, then merge with
`llvm-profdata merge -o vodka.profdata *.profraw` (from `rustup component add llvm-tools`) and
`.\scripts\package-vannum.ps1 -PgoProfdata vodka.profdata`.
