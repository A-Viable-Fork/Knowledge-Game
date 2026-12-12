// Role: the installed themes, by name: the built-in ones shipped in native/assets/themes, and any
//   the caller adds from theme files.
// Contract: `parse_theme(text)` parses and validates one theme file and returns every problem;
//   `Registry::builtin()` holds the shipped themes, each already validated by the tests.
// Invariant: a registry never holds a theme that fails `Theme::validate`.

use crate::tokens::Theme;
use std::collections::BTreeMap;

/// The theme a galaxy gets when nothing chooses another.
pub const DEFAULT: &str = "galaxy";

const BUILTIN: [(&str, &str); 3] = [
    ("galaxy.json", include_str!("../../../assets/themes/galaxy.json")),
    ("star-chart.json", include_str!("../../../assets/themes/star-chart.json")),
    ("islands.json", include_str!("../../../assets/themes/islands.json")),
];

pub fn parse_theme(text: &str) -> Result<Theme, Vec<String>> {
    let t: Theme = serde_json::from_str(text).map_err(|e| vec![format!("the theme file does not parse: {e}")])?;
    t.validate()?;
    Ok(t)
}

#[derive(Debug, Clone, Default)]
pub struct Registry {
    themes: BTreeMap<String, Theme>,
}

impl Registry {
    pub fn builtin() -> Self {
        let mut r = Registry::default();
        for (file, text) in BUILTIN {
            r.add(text).unwrap_or_else(|e| panic!("built-in theme {file} is invalid: {}", e.join("; ")));
        }
        r
    }

    /// Install a theme from its file text. A name already installed is refused, not replaced.
    pub fn add(&mut self, text: &str) -> Result<&Theme, Vec<String>> {
        let t = parse_theme(text)?;
        if self.themes.contains_key(&t.name) {
            return Err(vec![format!("a theme named {} is already installed", t.name)]);
        }
        let name = t.name.clone();
        Ok(self.themes.entry(name).or_insert(t))
    }

    pub fn get(&self, name: &str) -> Option<&Theme> {
        self.themes.get(name)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.themes.keys().map(|s| s.as_str())
    }

    pub fn themes(&self) -> impl Iterator<Item = &Theme> {
        self.themes.values()
    }

    pub fn default_theme(&self) -> &Theme {
        self.themes.get(DEFAULT).expect("the default theme is built in")
    }
}
