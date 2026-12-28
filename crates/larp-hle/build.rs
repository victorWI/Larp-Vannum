// Larp-Vannum: `vannum_pgo` is set beside `-C profile-generate` by `build-release.ps1
// -ProfileGenerate` (scripts/PGO.md). Declared here, not in the workspace Cargo.toml, which
// is an input of the translator's sources digest (a change there makes the shipped translation
// manifest stale). A cfg, not a feature: a feature changes the crate's symbol names.
fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(vannum_pgo)");
}
