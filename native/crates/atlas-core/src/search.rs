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
//   `search_atlas(atlas, query, os, kinds)` runs `search` over every galaxy the mode shows, keeps
//   the claim states in `kinds`, and orders hits by where they matched, then galaxy, then claim
//   position. Each hit says whether the galaxy's lens shows it, the rule the card obeys.

use crate::kernel::Kernel;
use crate::state::{claim_state, ClaimState};
use crate::world::{Atlas, ClaimKey};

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

/// One hit across the atlas: where the claim is, the hit, and whether its galaxy's lens shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtlasHit {
    pub key: ClaimKey,
    pub hit: Hit,
    pub shown: bool,
}

pub fn search_atlas(a: &Atlas, query: &str, os: bool, kinds: &[ClaimState]) -> Vec<AtlasHit> {
    let mut out: Vec<(MatchOn, usize, usize, AtlasHit)> = Vec::new();
    for (gi, g) in a.galaxies.iter().enumerate() {
        if !a.live(gi, os) {
            continue;
        }
        for hit in search(&g.kernel, query) {
            let Some(ci) = g.kernel.claims.iter().position(|c| c.id == hit.id) else { continue };
            if !kinds.contains(&claim_state(&g.kernel.claims[ci])) {
                continue;
            }
            let key = ClaimKey { galaxy: gi, claim: ci };
            out.push((hit.on, gi, ci, AtlasHit { key, shown: a.shown(key, os), hit }));
        }
    }
    out.sort_by_key(|(on, gi, ci, _)| (*on, *gi, *ci));
    out.into_iter().map(|(_, _, _, h)| h).collect()
}
