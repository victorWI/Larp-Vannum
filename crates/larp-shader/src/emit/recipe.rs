//! Larp-Vannum: one program translated in another way than the run's settings ask for, beside
//! its usual translation, to compare the two while the title runs (`larp-gpu`'s
//! `pipeline::sorts`). Nothing here applies outside [`translate_as`]: every other translation
//! comes out as before, byte for byte.

use super::{HostShader, lower};
use crate::{ShaderError, with_translation_setting};
use std::cell::Cell;
use std::sync::OnceLock;

/// How a program is translated by [`translate_as`]. The default is the run's own way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Recipe {
    /// The clean-up passes ([`super::shader_opt`]) in place of the run's.
    pub passes: Option<u32>,
    /// The profile (`LARP_SHADER_PROFILES`' names) in place of the program's.
    pub profile: Option<&'static str>,
    /// Without what the translator does to the code beyond the passes' bits.
    pub plain: bool,
    /// Every binding in its table, none promoted to the root signature.
    pub unpromoted: bool,
    /// For waves of 32 lanes, as on a host that has no wider ones.
    pub wave32: bool,
}

/// The passes LarpCity 1.3.1 runs: dead code, constants, one instruction for one value, what
/// a branch says, one read for one place (in a block, and of what cannot change over the
/// blocks above), and the first-lane reads.
pub const LARPCITY_PASSES: u32 = 127;

thread_local! {
    static PASSES: Cell<Option<u32>> = const { Cell::new(None) };
    static PROFILE: Cell<Option<&'static str>> = const { Cell::new(None) };
    static PLAIN: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn passes() -> Option<u32> {
    PASSES.get()
}

pub(super) fn profile() -> Option<&'static str> {
    PROFILE.get()
}

pub(crate) fn plain() -> bool {
    PLAIN.get()
}

/// A switch of the translator that is on unless its variable turns it off, read once for the
/// run; off in a plain translation.
pub(crate) fn switch(on: &OnceLock<bool>, name: &str) -> bool {
    !plain() && *on.get_or_init(|| lower::env_switch_on(name))
}

/// `container` translated by `recipe`. Not kept in any cache.
pub fn translate_as(container: &[u8], recipe: Recipe) -> Result<HostShader, ShaderError> {
    let translate = || super::translate(container);
    let wide = || if recipe.wave32 { lower::with_forced_wave32(translate) } else { translate() };
    let bound = || if recipe.unpromoted { lower::with_promote_cbvs_disabled(wide) } else { wide() };
    with_translation_setting(&PASSES, recipe.passes, || {
        with_translation_setting(&PROFILE, recipe.profile, || with_translation_setting(&PLAIN, recipe.plain, bound))
    })
}

#[cfg(test)]
mod recipe_tests {
    use super::*;

    #[test]
    fn a_recipe_holds_for_its_own_translation_only() {
        let usual = super::super::shader_opt();
        let seen = with_translation_setting(&PASSES, Some(LARPCITY_PASSES), super::super::shader_opt);
        assert_eq!(seen, LARPCITY_PASSES);
        assert_eq!(super::super::shader_opt(), usual);
        static ON: OnceLock<bool> = OnceLock::new();
        assert!(!with_translation_setting(&PLAIN, true, || switch(&ON, "LARP_NOT_A_SWITCH")));
        assert!(switch(&ON, "LARP_NOT_A_SWITCH"));
        assert!(translate_as(b"nothing", Recipe { plain: true, ..Recipe::default() }).is_err());
        assert!(!plain());
    }
}
