// Role: chooses each galaxy's theme from the user's settings, through a cascade: the user's default
//   theme, then a rule by the kernel's domain, then a choice for that kernel, then the user's own
//   star shapes (for every galaxy, then for that kernel).
// Contract: `resolve(registry, settings, document)` is a pure function of its inputs; it returns the
//   resolved theme or one sentence saying why it cannot, naming the theme or the pair of states.
// Invariant: settings are keyed by document id and live with the user, never in the kernel file; a
//   resolved theme always passes `Theme::validate`, so a user's shapes can never merge two states.

use crate::registry::{DEFAULT, Registry};
use crate::shapes::Shape;
use crate::tokens::{StateName, Theme, distinct_shapes};
use atlas_core::kernel::Document;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// the user's default theme; the built-in default when unset
    pub default_theme: Option<String>,
    /// theme by domain, such as "physics": "galaxy"
    pub domains: BTreeMap<String, String>,
    /// theme by document id
    pub kernels: BTreeMap<String, String>,
    /// the user's own star shapes, in every galaxy
    pub shapes: BTreeMap<StateName, Shape>,
    /// the user's own star shapes for one document id, over `shapes`
    pub kernel_shapes: BTreeMap<String, BTreeMap<StateName, Shape>>,
}

/// The domain a kernel declares, read from its document's own fields.
pub fn domain_of(doc: &Document) -> Option<&str> {
    doc.extra.get("domain").and_then(|v| v.as_str())
}

pub fn resolve(reg: &Registry, s: &Settings, doc: &Document) -> Result<Theme, String> {
    let mut name = (s.default_theme.as_deref().unwrap_or(DEFAULT), "your default".to_string());
    if let Some(d) = domain_of(doc) {
        if let Some(t) = s.domains.get(d) {
            name = (t, format!("the domain {d}"));
        }
    }
    if let Some(t) = s.kernels.get(&doc.id) {
        name = (t, format!("kernel {}", doc.id));
    }
    let mut theme = reg.get(name.0).cloned().ok_or_else(|| format!("theme {}, chosen for {}, is not installed", name.0, name.1))?;
    for (state, shape) in s.shapes.iter().chain(s.kernel_shapes.get(&doc.id).into_iter().flatten()) {
        theme.style_mut(*state).shape = *shape;
    }
    distinct_shapes(&theme).map_err(|pairs| format!("your star shapes for {} are refused: {}", doc.id, pairs.join("; ")))?;
    Ok(theme)
}
