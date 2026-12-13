// Role: parses and validates one kernel file in the provisional format (document, parts, claims,
//   edges) into typed data, keeping unknown fields and collecting warnings where the format is
//   ambiguous.
// Contract: `parse_kernel(text)` returns `Ok(Loaded { kernel, warnings })` or `Err(KernelError)`
//   whose message names the first violation; it never panics on any input text.
//   `parse_standing(text)` reads a generated standing input and `apply_standing` joins it to a
//   parsed kernel, refusing a file for another kernel or one that names a claim the kernel lacks.
// Invariant: a kernel that parses has unique claim ids, every unit and summary reference and every
//   consists_of reference resolves inside the kernel, and the consists_of graph is acyclic; edges
//   may name claims outside the kernel (resolved later, across kernels). Under the SK-31 ruling the
//   file's `glyph` is a grade written into the file: it is still parsed, so a bad value is still a
//   format error, but nothing outside this module reads it; standing comes from the generated input.

use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Kernel {
    pub document: Document,
    pub parts: Vec<Part>,
    pub claims: Vec<Claim>,
    #[serde(default)]
    pub edges: Vec<Edge>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Document {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub thesis: String,
    #[serde(default)]
    pub private: bool,
    #[serde(default)]
    pub layout_hint: Option<LayoutHint>,
    #[serde(default)]
    pub source: Option<Source>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
pub struct LayoutHint {
    pub x: f32,
    pub y: f32,
    #[serde(default)]
    pub radius: Option<f32>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Source {
    pub repo: String,
    pub path: String,
    pub commit: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Part {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub summary: Summary,
    #[serde(default)]
    pub units: Vec<Unit>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Summary {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub compresses: Vec<String>,
}

/// A unit is either a reference to a claim or a run of prose. Parsed by hand from the raw object
/// so that an object carrying both keys, or neither, is reported rather than silently resolved.
#[derive(Debug, Clone, PartialEq)]
pub enum Unit {
    Claim(String),
    Prose(String),
}

impl<'de> Deserialize<'de> for Unit {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let m = Map::<String, Value>::deserialize(d)?;
        let claim = m.get("claim");
        let prose = m.get("prose");
        match (claim, prose) {
            (Some(Value::String(c)), None) => Ok(Unit::Claim(c.clone())),
            (None, Some(Value::String(p))) => Ok(Unit::Prose(p.clone())),
            (Some(_), Some(_)) => Err(serde::de::Error::custom("a unit carries both `claim` and `prose`")),
            _ => Err(serde::de::Error::custom("a unit needs exactly one of `claim` (string) or `prose` (string)")),
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Truth,
    Rightness,
    Expression,
    Utility,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Mark {
    Read,
    Secondary,
    Inferred,
    Recalled,
    Unknown,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Glyph {
    Read,
    Secondary,
    Conjecture,
    Killed,
}

/// A claim's standing as the gate reports it: what the kernel's author cannot write. A claim with no
/// standing entry stands, and its display state repeats its mark (SK-31 ruling, 2026-12-11).
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Standing {
    Conjecture,
    Killed,
}

impl Standing {
    pub fn name(self) -> &'static str {
        match self {
            Standing::Conjecture => "conjecture",
            Standing::Killed => "killed",
        }
    }
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Truth => "truth",
            Kind::Rightness => "rightness",
            Kind::Expression => "expression",
            Kind::Utility => "utility",
        }
    }
}
impl Mark {
    pub fn name(self) -> &'static str {
        match self {
            Mark::Read => "read",
            Mark::Secondary => "secondary",
            Mark::Inferred => "inferred",
            Mark::Recalled => "recalled",
            Mark::Unknown => "unknown",
        }
    }
}
impl Glyph {
    pub const ALL: [Glyph; 4] = [Glyph::Read, Glyph::Secondary, Glyph::Conjecture, Glyph::Killed];
    pub fn name(self) -> &'static str {
        match self {
            Glyph::Read => "read",
            Glyph::Secondary => "secondary",
            Glyph::Conjecture => "conjecture",
            Glyph::Killed => "killed",
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Receipt {
    pub path: String,
    pub commit: String,
    pub quote: String,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Claim {
    pub id: String,
    pub text: String,
    pub kind: Kind,
    pub mark: Mark,
    /// The provisional format's stored grade (SK-31). Parsed and validated, read by nothing outside
    /// this module; removed from the format when epistack's record type is vendored.
    #[serde(default)]
    pub glyph: Option<Glyph>,
    /// Joined from the generated standing input by `apply_standing`; never read from the kernel file.
    #[serde(skip)]
    pub standing: Option<Standing>,
    #[serde(default)]
    pub receipt: Option<Receipt>,
    #[serde(default)]
    pub consists_of: Vec<String>,
    #[serde(default)]
    pub weak: bool,
    #[serde(default)]
    pub held: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub rel: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KernelError {
    pub message: String,
}

impl fmt::Display for KernelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for KernelError {}

fn err<T>(m: impl Into<String>) -> Result<T, KernelError> {
    Err(KernelError { message: m.into() })
}

/// A generated standing input for one kernel: kept apart from the authored kernel file and marked
/// as generated, until the gate's own output reaches `native/` through epistack's record type.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct StandingInput {
    pub generated: bool,
    pub generator: String,
    /// the document id of the kernel this standing belongs to
    pub kernel: String,
    pub standing: BTreeMap<String, Standing>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The file name that marks a standing input; `x.standing.json` belongs beside the kernel `x.json`.
pub const STANDING_SUFFIX: &str = ".standing.json";

pub fn parse_standing(text: &str) -> Result<StandingInput, KernelError> {
    let s: StandingInput = match serde_json::from_str(text) {
        Ok(s) => s,
        Err(e) => return err(format!("not a standing input: {e}")),
    };
    if !s.generated {
        return err("a standing input must say generated: true; standing is never authored");
    }
    if s.kernel.trim().is_empty() {
        return err("a standing input names no kernel");
    }
    Ok(s)
}

/// Joins `s` to `k`: every claim named gets its standing, every other claim has none.
pub fn apply_standing(k: &mut Kernel, s: &StandingInput) -> Result<(), KernelError> {
    if s.kernel != k.document.id {
        return err(format!("standing input is for kernel {}, not {}", s.kernel, k.document.id));
    }
    for id in s.standing.keys() {
        if !k.claims.iter().any(|c| &c.id == id) {
            return err(format!("standing input names claim {id}, which kernel {} does not define", k.document.id));
        }
    }
    for c in &mut k.claims {
        c.standing = s.standing.get(&c.id).copied();
    }
    Ok(())
}

/// A parsed kernel and the warnings its validation raised (ambiguities that did not block loading).
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub kernel: Kernel,
    pub warnings: Vec<String>,
}

pub fn parse_kernel(text: &str) -> Result<Loaded, KernelError> {
    let kernel: Kernel = match serde_json::from_str(text) {
        Ok(k) => k,
        Err(e) => return err(format!("not a kernel: {e}")),
    };
    let warnings = validate(&kernel)?;
    Ok(Loaded { kernel, warnings })
}

fn validate(k: &Kernel) -> Result<Vec<String>, KernelError> {
    let mut w = Vec::new();
    if k.document.id.trim().is_empty() {
        return err("document.id is empty");
    }
    if k.parts.is_empty() {
        return err("kernel has no parts");
    }
    if k.document.source.is_none() {
        w.push("document.source is missing".to_string());
    }
    let mut ids = BTreeMap::new();
    for (i, c) in k.claims.iter().enumerate() {
        if c.id.trim().is_empty() {
            return err(format!("claim {i} has an empty id"));
        }
        if ids.insert(c.id.as_str(), i).is_some() {
            return err(format!("claim id {} appears twice", c.id));
        }
    }
    let mut part_ids = BTreeSet::new();
    let mut placed: BTreeMap<&str, &str> = BTreeMap::new();
    for p in &k.parts {
        if !part_ids.insert(p.id.as_str()) {
            return err(format!("part id {} appears twice", p.id));
        }
        for u in &p.units {
            if let Unit::Claim(c) = u {
                if !ids.contains_key(c.as_str()) {
                    return err(format!("part {} names claim {c}, which the kernel does not define", p.id));
                }
                if let Some(prev) = placed.insert(c.as_str(), p.id.as_str()) {
                    w.push(format!("claim {c} is a unit of both {prev} and {}; drawn at its first place", p.id));
                    placed.insert(c.as_str(), prev);
                }
            }
        }
        for c in &p.summary.compresses {
            if !ids.contains_key(c.as_str()) {
                return err(format!("summary of part {} compresses {c}, which the kernel does not define", p.id));
            }
        }
    }
    // consists_of: references resolve, graph acyclic, each subclaim has one parent.
    let mut parent: BTreeMap<&str, &str> = BTreeMap::new();
    for c in &k.claims {
        for s in &c.consists_of {
            if !ids.contains_key(s.as_str()) {
                return err(format!("claim {} consists of {s}, which the kernel does not define", c.id));
            }
            if s == &c.id {
                return err(format!("claim {} consists of itself", c.id));
            }
            if let Some(prev) = parent.get(s.as_str()) {
                w.push(format!("claim {s} is a subclaim of both {prev} and {}; nested under {prev}", c.id));
            } else {
                parent.insert(s.as_str(), c.id.as_str());
            }
        }
    }
    // cycle check by walking parents
    for c in &k.claims {
        let mut seen = BTreeSet::new();
        let mut cur = c.id.as_str();
        while let Some(p) = parent.get(cur) {
            if !seen.insert(cur) {
                return err(format!("consists_of forms a cycle through {}", c.id));
            }
            cur = p;
        }
    }
    for c in &k.claims {
        if placed.contains_key(c.id.as_str()) && parent.contains_key(c.id.as_str()) {
            w.push(format!("claim {} is both a unit and a subclaim; drawn as a unit", c.id));
        }
        if !placed.contains_key(c.id.as_str()) && !parent.contains_key(c.id.as_str()) {
            w.push(format!("claim {} is in no part and no claim's consists_of; drawn after the last part's claims", c.id));
        }
    }
    for e in &k.edges {
        if e.rel != "rests-on" {
            w.push(format!("edge {} -> {} has rel {:?}; only rests-on is drawn", e.from, e.to, e.rel));
        }
        if !ids.contains_key(e.from.as_str()) && !ids.contains_key(e.to.as_str()) {
            w.push(format!("edge {} -> {} names no claim of this kernel", e.from, e.to));
        }
    }
    Ok(w)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../../../assets/kernels/sample-kernel-invented.json");

    #[test]
    fn fixture_loads() {
        let l = parse_kernel(FIXTURE).expect("fixture parses");
        assert_eq!(l.kernel.document.id, "invented-lighthouse");
        assert_eq!(l.kernel.parts.len(), 3);
        assert_eq!(l.kernel.claims.len(), 11);
        assert!(l.kernel.document.extra.contains_key("note_for_readers"), "unknown fields are kept");
        assert!(l.warnings.iter().any(|w| w.contains("LH-USEFUL")), "orphan claim is reported: {:?}", l.warnings);
    }

    #[test]
    fn standing_joins_and_refuses_strangers() {
        let mut k = parse_kernel(FIXTURE).unwrap().kernel;
        let s = parse_standing(r#"{"generated":true,"generator":"t","kernel":"invented-lighthouse","standing":{"LH-PROSE":"killed"}}"#).unwrap();
        apply_standing(&mut k, &s).unwrap();
        assert_eq!(k.claims.iter().filter(|c| c.standing.is_some()).count(), 1);
        let other = parse_standing(r#"{"generated":true,"generator":"t","kernel":"elsewhere","standing":{}}"#).unwrap();
        assert!(apply_standing(&mut k, &other).unwrap_err().message.contains("not invented-lighthouse"));
        let stranger = parse_standing(r#"{"generated":true,"generator":"t","kernel":"invented-lighthouse","standing":{"NOPE":"killed"}}"#).unwrap();
        assert!(apply_standing(&mut k, &stranger).unwrap_err().message.contains("NOPE"));
        for (text, needle) in [
            (r#"{"generated":false,"generator":"t","kernel":"k","standing":{}}"#, "generated: true"),
            (r#"{"generated":true,"generator":"t","kernel":"k","standing":{"X":"secondary"}}"#, "not a standing input"),
            (r#"{"generated":true,"generator":"t","kernel":" ","standing":{}}"#, "names no kernel"),
        ] {
            assert!(parse_standing(text).unwrap_err().message.contains(needle), "{text}");
        }
    }

    #[test]
    fn malformed_is_rejected_with_message() {
        let cases: &[(&str, &str)] = &[
            ("{", "not a kernel"),
            ("[]", "not a kernel"),
            (r#"{"document":{"id":"a","title":"t"},"parts":[],"claims":[]}"#, "no parts"),
            (r#"{"document":{"id":"a","title":"t"},"parts":[{"id":"p","title":"P","units":[{"claim":"X"}]}],"claims":[]}"#, "does not define"),
            (r#"{"document":{"id":"a","title":"t"},"parts":[{"id":"p","title":"P","units":[{"claim":"X","prose":"y"}]}],"claims":[]}"#, "both"),
            (r#"{"document":{"id":"a","title":"t"},"parts":[{"id":"p","title":"P"}],"claims":[{"id":"X","text":"x","kind":"truth","mark":"read","glyph":"shiny"}]}"#, "shiny"),
            (r#"{"document":{"id":"a","title":"t"},"parts":[{"id":"p","title":"P"}],"claims":[{"id":"X","text":"x","kind":"truth","mark":"read","glyph":"read","consists_of":["Y"]},{"id":"Y","text":"y","kind":"truth","mark":"read","glyph":"read","consists_of":["X"]}]}"#, "cycle"),
            (r#"{"document":{"id":"a","title":"t"},"parts":[{"id":"p","title":"P"}],"claims":[{"id":"X","text":"x","kind":"truth","mark":"read","glyph":"read"},{"id":"X","text":"x","kind":"truth","mark":"read","glyph":"read"}]}"#, "twice"),
        ];
        for (text, needle) in cases {
            let e = parse_kernel(text).expect_err(text);
            assert!(e.message.contains(needle), "{text}: message {:?} lacks {needle:?}", e.message);
        }
    }
}
