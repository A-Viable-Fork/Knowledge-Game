// Role: holds every loaded kernel as a galaxy with its fixed centre and layout, the cross-kernel
//   claim index, the support relation (rests-on) in both directions, per-galaxy lenses and the
//   record of files that were rejected.
// Contract: `Atlas::add(name, text, fonts)` parses, lays out and places one kernel, or records why
//   it was rejected; it returns the new galaxy index or the error message. `add_standing(name, text)`
//   holds a generated standing input until its kernel arrives, and refuses one whose kernel is
//   already laid out. `shown(key, os)` says whether a claim passes its galaxy's lens in the given mode.
// Invariant: `add` appends; it never changes the centre or layout of a galaxy already present, so
//   standing joins a kernel only before the kernel is laid out (sources list standing inputs first).
//   Support edges are rebuilt from all kernels after each add, so an edge naming a claim in a
//   kernel loaded later resolves when that kernel arrives.

use crate::kernel::{Kernel, StandingInput, apply_standing, parse_kernel, parse_standing};
use crate::state::{ClaimState, claim_state};
use crate::layout::{Fonts, GalaxyLayout, layout_galaxy, place};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClaimKey {
    pub galaxy: usize,
    pub claim: usize,
}

/// A galaxy's own filter. Filtered claims fade; nothing moves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lens {
    pub read: bool,
    pub secondary: bool,
    pub conjecture: bool,
    /// killed claims show in every view, dimmed by the theme (D5)
    pub killed: bool,
    /// show only weak claims and the claims resting directly on one
    pub weak_only: bool,
    /// OS mode only: show only held claims
    pub held_only: bool,
}

impl Default for Lens {
    fn default() -> Self {
        Lens { read: true, secondary: true, conjecture: true, killed: true, weak_only: false, held_only: false }
    }
}

impl Lens {
    /// Whether claims in state `st` pass; a question (`None`) has no switch and always passes.
    pub fn state(&self, st: ClaimState) -> bool {
        match st {
            ClaimState::Read => self.read,
            ClaimState::Secondary => self.secondary,
            ClaimState::Conjecture => self.conjecture,
            ClaimState::Killed => self.killed,
            ClaimState::None => true,
        }
    }
    pub fn state_mut(&mut self, st: ClaimState) -> Option<&mut bool> {
        match st {
            ClaimState::Read => Some(&mut self.read),
            ClaimState::Secondary => Some(&mut self.secondary),
            ClaimState::Conjecture => Some(&mut self.conjecture),
            ClaimState::Killed => Some(&mut self.killed),
            ClaimState::None => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Galaxy {
    pub source: String,
    pub kernel: Kernel,
    pub warnings: Vec<String>,
    pub center: (f32, f32),
    pub layout: GalaxyLayout,
    pub lens: Lens,
}

#[derive(Debug, Clone, Default)]
pub struct Atlas {
    pub galaxies: Vec<Galaxy>,
    pub index: BTreeMap<String, ClaimKey>,
    /// what each claim rests on, per galaxy per claim
    pub up: Vec<Vec<Vec<ClaimKey>>>,
    /// what rests on each claim
    pub down: Vec<Vec<Vec<ClaimKey>>>,
    /// edges whose endpoints are not both loaded: (from, to)
    pub dangling: Vec<(String, String)>,
    /// files that were rejected, with the reason
    pub rejected: Vec<(String, String)>,
    /// standing inputs waiting for their kernel, by the kernel's document id: (source, input)
    pub standing: BTreeMap<String, (String, StandingInput)>,
}

impl Atlas {
    pub fn add(&mut self, source: &str, text: &str, fonts: &Fonts) -> Result<usize, String> {
        let r = self.try_add(source, text, fonts);
        if let Err(e) = &r {
            self.rejected.push((source.to_string(), e.clone()));
        }
        r
    }

    pub fn add_standing(&mut self, source: &str, text: &str) -> Result<(), String> {
        let r = self.try_add_standing(source, text);
        if let Err(e) = &r {
            self.rejected.push((source.to_string(), e.clone()));
        }
        r
    }

    fn try_add_standing(&mut self, source: &str, text: &str) -> Result<(), String> {
        let s = parse_standing(text).map_err(|e| e.message)?;
        if self.galaxies.iter().any(|g| g.kernel.document.id == s.kernel) {
            return Err(format!("kernel {} is already laid out; its standing input has to load before it", s.kernel));
        }
        if let Some((prev, _)) = self.standing.get(&s.kernel) {
            return Err(format!("kernel {} already has a standing input, from {prev}", s.kernel));
        }
        self.standing.insert(s.kernel.clone(), (source.to_string(), s));
        Ok(())
    }

    fn try_add(&mut self, source: &str, text: &str, fonts: &Fonts) -> Result<usize, String> {
        let loaded = parse_kernel(text).map_err(|e| e.message)?;
        let mut k = loaded.kernel;
        let joined = match self.standing.get(&k.document.id) {
            Some((_, s)) => {
                apply_standing(&mut k, s).map_err(|e| e.message)?;
                true
            }
            None => false,
        };
        if self.galaxies.iter().any(|g| g.kernel.document.id == k.document.id) {
            return Err(format!("document id {} is already loaded", k.document.id));
        }
        for c in &k.claims {
            if let Some(prev) = self.index.get(&c.id) {
                let other = &self.galaxies[prev.galaxy].kernel.document.id;
                return Err(format!("claim id {} is already defined by kernel {other}", c.id));
            }
        }
        let layout = layout_galaxy(&k, fonts);
        let placed: Vec<(f32, f32, f32)> = self.galaxies.iter().map(|g| (g.center.0, g.center.1, g.layout.footprint)).collect();
        let center = place(k.document.layout_hint, layout.footprint, &placed);
        let mut warnings = loaded.warnings;
        if joined {
            self.standing.remove(&k.document.id);
        } else {
            warnings.push("no generated standing input; each claim shows its mark, and weaker marks show as conjecture".to_string());
        }
        if let Some(h) = k.document.layout_hint {
            if (h.x, h.y) != center {
                warnings.push(format!("layout_hint ({}, {}) overlaps a loaded galaxy; placed at ({:.0}, {:.0})", h.x, h.y, center.0, center.1));
            }
        }
        let gi = self.galaxies.len();
        for (ci, c) in k.claims.iter().enumerate() {
            self.index.insert(c.id.clone(), ClaimKey { galaxy: gi, claim: ci });
        }
        self.galaxies.push(Galaxy { source: source.to_string(), kernel: k, warnings, center, layout, lens: Lens::default() });
        self.rebuild_edges();
        Ok(gi)
    }

    fn rebuild_edges(&mut self) {
        self.up = self.galaxies.iter().map(|g| vec![Vec::new(); g.kernel.claims.len()]).collect();
        self.down = self.up.clone();
        self.dangling.clear();
        for g in &self.galaxies {
            for e in &g.kernel.edges {
                if e.rel != "rests-on" {
                    continue;
                }
                match (self.index.get(&e.from), self.index.get(&e.to)) {
                    (Some(&a), Some(&b)) => {
                        if !self.up[a.galaxy][a.claim].contains(&b) {
                            self.up[a.galaxy][a.claim].push(b);
                            self.down[b.galaxy][b.claim].push(a);
                        }
                    }
                    _ => self.dangling.push((e.from.clone(), e.to.clone())),
                }
            }
        }
    }

    pub fn claim(&self, k: ClaimKey) -> &crate::kernel::Claim {
        &self.galaxies[k.galaxy].kernel.claims[k.claim]
    }

    pub fn is_private(&self, galaxy: usize) -> bool {
        self.galaxies[galaxy].kernel.document.private
    }

    /// Galaxy visible in this mode.
    pub fn live(&self, galaxy: usize, os: bool) -> bool {
        os || !self.is_private(galaxy)
    }

    pub fn shown(&self, k: ClaimKey, os: bool) -> bool {
        if !self.live(k.galaxy, os) {
            return false;
        }
        let c = self.claim(k);
        let lens = &self.galaxies[k.galaxy].lens;
        if !lens.state(claim_state(c)) {
            return false;
        }
        if lens.weak_only && !c.weak && !self.up[k.galaxy][k.claim].iter().any(|u| self.claim(*u).weak) {
            return false;
        }
        if os && lens.held_only && !c.held {
            return false;
        }
        true
    }

    /// How many claims rest on this one, directly or through others (the star's weight).
    pub fn support_weight(&self, k: ClaimKey) -> usize {
        let mut seen = std::collections::BTreeSet::new();
        let mut stack = vec![k];
        while let Some(x) = stack.pop() {
            for d in &self.down[x.galaxy][x.claim] {
                if seen.insert(*d) {
                    stack.push(*d);
                }
            }
        }
        seen.remove(&k);
        seen.len()
    }

    /// World position (page coordinates) of a claim's star.
    pub fn star_pos(&self, k: ClaimKey) -> Option<(f32, f32)> {
        let g = &self.galaxies[k.galaxy];
        g.layout.star_of[k.claim].map(|si| {
            let s = &g.layout.stars[si];
            (g.center.0 + s.x, g.center.1 + s.y)
        })
    }

    /// Claims that list this one in their consists_of (normally one).
    pub fn parents(&self, k: ClaimKey) -> Vec<ClaimKey> {
        let id = &self.claim(k).id;
        let g = &self.galaxies[k.galaxy];
        g.kernel
            .claims
            .iter()
            .enumerate()
            .filter(|(_, c)| c.consists_of.iter().any(|s| s == id))
            .map(|(c, _)| ClaimKey { galaxy: k.galaxy, claim: c })
            .collect()
    }

    /// The claims this one consists of, in the kernel's order.
    pub fn subclaims(&self, k: ClaimKey) -> Vec<ClaimKey> {
        self.claim(k).consists_of.iter().filter_map(|s| self.index.get(s).copied()).collect()
    }

    pub fn part_of(&self, k: ClaimKey) -> Option<usize> {
        let g = &self.galaxies[k.galaxy];
        g.layout.star_of[k.claim].map(|si| g.layout.stars[si].part)
    }
}
