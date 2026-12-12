// Role: deterministic text search over one loaded kernel, so a map can fly to a claim by its id or
//   its words.
// Contract: `search(kernel, query)` returns every claim whose id or text contains the case-folded
//   query, as `Hit { id, on, killed }`, ordered by `on` (exact id, then id, then text) and then by
//   the claim's position in `kernel.claims`. An empty or all-whitespace query returns no hits.
//   Killed claims are always returned, each with `killed` set; hiding or dimming them is the
//   caller's decision. Killed is read through `claim_state`, the one place a recorded mark becomes a
//   drawn state.
// Invariant: a pure function of its inputs: no engine, no randomness, no clock, no locale. Case
//   folding maps each char through `char::to_lowercase` independently of its neighbours, so the
//   query and the claim fold the same way on every machine.

use crate::kernel::Kernel;
use crate::state::{claim_state, ClaimState};

/// Where a claim matched, in result order: an exact id match sorts first, then a match inside the
/// id, then a match inside the claim text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MatchOn {
    IdExact,
    Id,
    Text,
}

/// One search result: the claim id, where it matched, and whether the claim is killed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub id: String,
    pub on: MatchOn,
    pub killed: bool,
}

/// Context-free case folding: each char lowercased on its own, so a substring of the folded text
/// is the fold of a substring of the original.
fn fold(s: &str) -> String {
    s.chars().flat_map(char::to_lowercase).collect()
}

pub fn search(kernel: &Kernel, query: &str) -> Vec<Hit> {
    let q = fold(query.trim());
    if q.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<(MatchOn, usize, Hit)> = Vec::new();
    for (index, claim) in kernel.claims.iter().enumerate() {
        let id = fold(&claim.id);
        let on = if id == q {
            MatchOn::IdExact
        } else if id.contains(&q) {
            MatchOn::Id
        } else if fold(&claim.text).contains(&q) {
            MatchOn::Text
        } else {
            continue;
        };
        let killed = claim_state(claim) == ClaimState::Killed;
        hits.push((on, index, Hit { id: claim.id.clone(), on, killed }));
    }
    hits.sort_by_key(|(on, index, _)| (*on, *index));
    hits.into_iter().map(|(_, _, hit)| hit).collect()
}
