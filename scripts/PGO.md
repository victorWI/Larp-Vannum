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

3. **Hand the counts to CI.** Once, make the release that holds them:

   ```sh
   gh release create pgo-data --repo victorWI/Larp-Vannum --prerelease --latest=false \
     --title "PGO play counts (not a release)" --notes "Raw profiles for build.yml, see scripts/PGO.md."
   ```

   Then for each zip, upload its `.profraw` files as they are (their names are unique):

   ```sh
   gh release upload pgo-data --repo victorWI/Larp-Vannum profile-*.profraw
   ```

4. **Release.** Every build that is not instrumented (a push to `main`, a hand-started one) merges
   all `.profraw` assets of `pgo-data` and builds with `-PgoProfdata`. With no `pgo-data` release,
   or no `.profraw` in it, the build is exactly as before.

## What the build log says

- Step "Profile from play": the SHA-256 of each raw file and of the merged `vodka.profdata`, also
  in the run's summary; or that there was no profile.
- Step "Build and pack": `Verified PGO profile with <toolchain> (<n> functions).` and
  `Runtime build inputs: {..."pgoProfdataSha256":"..."}`, the same hash.

## Old counts

Counts fit the code they came from. Functions changed since are compiled without them; rustc says
so with warnings (`function control flow change detected`), which never fail the build. Profile
again after large changes to the hot paths, and always after a toolchain update: counts from a
build of another toolchain cannot be read, so the merge leaves them out, and if none are left the
release is built without a profile under a warning. Remove old files with
`gh release delete-asset pgo-data <name> --yes`; delete `pgo-data` to stop using profiles.

To see the gain, compare a test run of the release before with the one after, ideally with no
other change between them.

## How the instrumented build works

`build-release.ps1 -ProfileGenerate` (or `package-vannum.ps1 -ProfileGenerate`) adds
`-C profile-generate` and the `pgo-flush` feature. `preset::count_profile` names the file
`logs\vodka-%m.profraw` beside the executable (`%m`: every start of that build adds to one file)
and writes it every 30 seconds, starting the counts again after each write. That is needed
because the game ends with `ExitProcess` or `TerminateProcess`, which skip the runtime's own
write at exit, so up to the last 30 seconds are lost. `LLVM_PROFILE_FILE` cannot be used: the
runtime reads it before `main`. The C runtime opens the file by a narrow name: if the game log's
"instrumented build" line says `plain_ascii=false`, the install folder has letters that may stop
the file being written. `collect-logs.ps1` puts the files in the zip and then moves them to
`logs\profile-sent`, so the next zip has only newer counts.

A local build works the same way: `.\scripts\package-vannum.ps1 -ProfileGenerate`, then merge with
`llvm-profdata merge -o vodka.profdata *.profraw` (from `rustup component add llvm-tools`) and
`.\scripts\package-vannum.ps1 -PgoProfdata vodka.profdata`.
