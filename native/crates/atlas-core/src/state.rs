// Role: the one place in the workspace that turns a claim's recorded glyph into the state a theme
//   draws. Themes receive a `ClaimState` and never the glyph itself.
// Contract: `claim_state(&Claim)` and `glyph_state(Glyph)` are total and pure. `ClaimState::None` is
//   the state of a unit that carries no glyph (a question, under the proposed format revision);
//   nothing in today's format produces it, so it exists for themes to draw before it arrives.
// Invariant: when SK-31 is ruled, the mapping from the record to a state changes here and nowhere
//   else; no theme, scene or panel matches on the glyph to pick a colour or a shape.

use crate::kernel::{Claim, Glyph};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ClaimState {
    Read,
    Secondary,
    Conjecture,
    Killed,
    /// a unit with no state of its own, such as a question
    None,
}

impl ClaimState {
    pub const ALL: [ClaimState; 5] = [ClaimState::Read, ClaimState::Secondary, ClaimState::Conjecture, ClaimState::Killed, ClaimState::None];

    pub fn name(self) -> &'static str {
        match self {
            ClaimState::Read => "read",
            ClaimState::Secondary => "secondary",
            ClaimState::Conjecture => "conjecture",
            ClaimState::Killed => "killed",
            ClaimState::None => "question",
        }
    }
}

pub fn glyph_state(g: Glyph) -> ClaimState {
    match g {
        Glyph::Read => ClaimState::Read,
        Glyph::Secondary => ClaimState::Secondary,
        Glyph::Conjecture => ClaimState::Conjecture,
        Glyph::Killed => ClaimState::Killed,
    }
}

pub fn claim_state(c: &Claim) -> ClaimState {
    glyph_state(c.glyph)
}
