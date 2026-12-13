// Role: the one place in the workspace that turns a claim's record into the state a theme draws.
//   Themes receive a `ClaimState` and never the record's fields.
// Contract: `claim_state(&Claim)` is total and pure. Under the SK-31 ruling (2026-12-11) the state is
//   derived from the claim's standing, joined from the generated standing input, and its mark:
//   killed and conjecture are standing; a claim with no standing entry repeats its mark when the
//   mark is read or secondary, and is a conjecture for any weaker mark, since nothing has made it
//   stand. `ClaimState::None` is the state of a unit that carries no state (a question); the ruled
//   format does not name a question yet, so nothing produces it (SK-33).
// Invariant: the file's stored `glyph` is never read here or anywhere outside `kernel.rs`
//   (`tests/glyph_unread.rs`); no theme, scene or panel matches on the record to pick a colour or a
//   shape.

use crate::kernel::{Claim, Mark, Standing};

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
    /// the states a claim can have today, in lens order
    pub const CLAIM: [ClaimState; 4] = [ClaimState::Read, ClaimState::Secondary, ClaimState::Conjecture, ClaimState::Killed];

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

pub fn derive_state(standing: Option<Standing>, mark: Mark) -> ClaimState {
    match (standing, mark) {
        (Some(Standing::Killed), _) => ClaimState::Killed,
        (Some(Standing::Conjecture), _) => ClaimState::Conjecture,
        (None, Mark::Read) => ClaimState::Read,
        (None, Mark::Secondary) => ClaimState::Secondary,
        (None, Mark::Inferred | Mark::Recalled | Mark::Unknown) => ClaimState::Conjecture,
    }
}

pub fn claim_state(c: &Claim) -> ClaimState {
    derive_state(c.standing, c.mark)
}
