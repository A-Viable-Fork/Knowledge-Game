// Role: the first screen's levels: which area each star sits in, where the person is, and how they arranged it. No
//   drawing, no files and no launcher here.
// Contract: `Sky::build(rows, levels, arrangement)` places every row the launcher offers: where the levels file says,
//   else under More, else (with no levels) in one row. `level()` is what shows now and `current()` the star the person
//   is on. `move_by`, `go_in`, `go_out` and `find` move; `shift`, `favourite`, `hide` and `reset` arrange and return
//   the sentence to show. `parse_levels` and `parse_arrangement` refuse any other shape with a message.
// Invariant: a star that opens something names an id from the launcher's rows, and its password mark comes from that
//   row alone, so neither file can add something to run or hide that it asks for a password. A star marked keep, and
//   the way to it, cannot be hidden. Ids the arrangement names and this computer lacks are kept, so a part that comes
//   back finds its place.

use crate::launch::Listed;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const ROOT: usize = 0;
pub const FAVOURITES: usize = 1;
/// The one star that opens nothing: it starts arranging this screen.
pub const ARRANGE: &str = "arrange";
const MORE: &str = "more";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    /// what the arrangement remembers it by
    pub id: String,
    /// the launcher row it opens; a place with none holds others, or is `arrange`
    pub action: Option<String>,
    pub name: Option<String>,
    pub about: Option<String>,
    #[serde(default)]
    pub keep: bool,
    #[serde(default)]
    pub items: Vec<Place>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Levels {
    schema: String,
    pub areas: Vec<Place>,
    /// rows another star already covers, so they are not listed again under More
    #[serde(default)]
    pub covered: Vec<String>,
}

pub fn parse_levels(text: &str) -> Result<Levels, String> {
    let l: Levels = serde_json::from_str(text).map_err(|e| format!("the levels are in another shape: {e}"))?;
    if l.schema != "levels/1" {
        return Err(format!("the levels are {:?}, not \"levels/1\"", l.schema));
    }
    fn check(places: &[Place], depth: usize, seen: &mut HashSet<String>) -> Result<(), String> {
        for p in places {
            if p.id.trim().is_empty() || p.id == MORE || !seen.insert(p.id.clone()) {
                return Err(format!("the levels use the name {:?} twice, or it is reserved or empty", p.id));
            }
            if !p.items.is_empty() && (p.action.is_some() || depth == 3) {
                return Err(format!("{:?} cannot hold other stars: it opens something, or lies too deep", p.id));
            }
            check(&p.items, depth + 1, seen)?;
        }
        Ok(())
    }
    check(&l.areas, 1, &mut HashSet::new())?;
    Ok(l)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Colours {
    #[default]
    Night,
    Dusk,
    Plain,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
// a field from a later version is passed over, so going back a version keeps the rest
pub struct Arrangement {
    schema: String,
    #[serde(default)]
    pub order: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub favourites: Vec<String>,
    #[serde(default)]
    pub hidden: Vec<String>,
    /// stars the person has had before; any other is marked new
    #[serde(default)]
    pub seen: Vec<String>,
    #[serde(default, deserialize_with = "known")]
    pub colours: Colours,
    /// 0, 1 or 2: normal, larger, largest
    #[serde(default, deserialize_with = "known")]
    pub text: u8,
    #[serde(default, deserialize_with = "known")]
    pub still: bool,
}

impl Default for Arrangement {
    fn default() -> Self {
        Arrangement { schema: "arrangement/1".into(), order: BTreeMap::new(), favourites: vec![], hidden: vec![], seen: vec![], colours: Colours::Night, text: 0, still: false }
    }
}

/// A look this version does not know costs that one choice, never the order and favourites beside it.
fn known<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned + Default>(from: D) -> Result<T, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(from)?).unwrap_or_default())
}

pub fn parse_arrangement(text: &str) -> Result<Arrangement, String> {
    let mut a: Arrangement = serde_json::from_str(text).map_err(|e| format!("the arrangement is in another shape: {e}"))?;
    if a.schema != "arrangement/1" {
        return Err(format!("the arrangement is {:?}, not \"arrangement/1\"", a.schema));
    }
    a.text = a.text.min(2);
    Ok(a)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Star {
    pub id: String,
    pub name: String,
    pub about: String,
    /// the launcher id Enter asks for
    pub action: Option<String>,
    pub sudo: bool,
    pub keep: bool,
    pub parent: usize,
    kids: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct Sky {
    pub stars: Vec<Star>,
    pub arrangement: Arrangement,
    pub at: usize,
    pub arranging: bool,
    last: HashMap<usize, usize>,
}

impl Sky {
    pub fn build(rows: &[Listed], levels: Option<&Levels>, arrangement: Arrangement) -> Sky {
        let area = |id: &str, name: &str, about: &str| Star { id: id.into(), name: name.into(), about: about.into(), ..Default::default() };
        let mut sky = Sky { stars: vec![area("", "", ""), area("favourites", "Favourites", "The stars you marked.")], arrangement, at: ROOT, arranging: false, last: HashMap::new() };
        let by_id: HashMap<&str, &Listed> = rows.iter().map(|r| (r.id.as_str(), r)).collect();
        let mut placed = HashSet::new();
        for place in levels.iter().flat_map(|l| &l.areas) {
            sky.place(place, ROOT, &by_id, &mut placed);
        }
        let covered: HashSet<&str> = levels.iter().flat_map(|l| &l.covered).map(String::as_str).collect();
        let rest: Vec<&Listed> = rows.iter().filter(|r| !placed.contains(&r.id) && (r.id == "undo" || !covered.contains(r.id.as_str()))).collect();
        let under = if levels.is_some() && !rest.is_empty() { sky.add(area(MORE, "More", "What has no area of its own yet."), ROOT) } else { ROOT };
        for r in rest {
            let id = if sky.stars.iter().any(|s| s.id == r.id) { format!("action:{}", r.id) } else { r.id.clone() };
            sky.add(Star { id, name: r.name.clone(), about: r.about.clone(), action: Some(r.id.clone()), sudo: r.sudo, keep: r.id == "undo", ..Default::default() }, under);
        }
        if sky.arrangement.seen.is_empty() {
            sky.arrangement.seen = sky.stars[2..].iter().map(|s| s.id.clone()).collect();
        }
        sky
    }

    fn add(&mut self, mut star: Star, parent: usize) -> usize {
        star.parent = parent;
        self.stars.push(star);
        let i = self.stars.len() - 1;
        self.stars[parent].kids.push(i);
        i
    }

    fn place(&mut self, p: &Place, parent: usize, rows: &HashMap<&str, &Listed>, placed: &mut HashSet<String>) {
        let mut star = Star { id: p.id.clone(), name: p.name.clone().unwrap_or_default(), about: p.about.clone().unwrap_or_default(), keep: p.keep, ..Default::default() };
        if let Some(action) = &p.action {
            let Some(row) = rows.get(action.as_str()) else { return };
            placed.insert(action.clone());
            star.action = Some(action.clone());
            star.sudo = row.sudo;
            star.keep |= action == "undo";
            if star.name.is_empty() {
                star.name = row.name.clone();
            }
            if star.about.is_empty() {
                star.about = row.about.clone();
            }
        }
        if star.name.is_empty() {
            star.name = star.id.clone();
        }
        let i = self.add(star, parent);
        for item in &p.items {
            self.place(item, i, rows, placed);
        }
        if p.action.is_none() && p.id != ARRANGE && self.stars[i].kids.is_empty() {
            self.stars[parent].kids.pop();
            self.stars.pop();
        }
    }

    /// The stars of `of`, in the person's order; hidden ones only while arranging.
    pub fn inside(&self, of: usize) -> Vec<usize> {
        if of == FAVOURITES {
            return self.arrangement.favourites.iter().filter_map(|id| self.by_id(id)).collect();
        }
        let mut list = self.stars[of].kids.clone();
        if let Some(order) = self.arrangement.order.get(&self.stars[of].id) {
            // one that is not in the person's order yet goes last
            list.sort_by_key(|&i| order.iter().position(|id| *id == self.stars[i].id).unwrap_or(usize::MAX));
        }
        if !self.arranging {
            list.retain(|&i| !self.is_hidden(i));
        }
        if of == ROOT && self.arrangement.favourites.iter().any(|id| self.by_id(id).is_some()) {
            list.insert(0, FAVOURITES);
        }
        list
    }

    fn by_id(&self, id: &str) -> Option<usize> {
        (2..self.stars.len()).find(|&i| self.stars[i].id == id && !self.holds(i))
    }

    pub fn holds(&self, i: usize) -> bool {
        i == ROOT || i == FAVOURITES || !self.stars[i].kids.is_empty()
    }

    pub fn is_hidden(&self, i: usize) -> bool {
        self.arrangement.hidden.contains(&self.stars[i].id) && !self.must_show(i)
    }

    fn must_show(&self, i: usize) -> bool {
        i < 2 || self.stars[i].keep || self.stars[i].kids.iter().any(|&k| self.must_show(k))
    }

    pub fn is_favourite(&self, i: usize) -> bool {
        self.arrangement.favourites.contains(&self.stars[i].id)
    }

    /// New since the person last looked: the star itself, or something under it.
    pub fn is_new(&self, i: usize) -> bool {
        i > 1 && (!self.arrangement.seen.contains(&self.stars[i].id) || self.stars[i].kids.iter().any(|&k| self.is_new(k)))
    }

    /// The person is on the current star, so it is new no longer. True when that changed something to save.
    pub fn look(&mut self) -> bool {
        match self.current() {
            Some(i) if i > 1 && !self.arrangement.seen.contains(&self.stars[i].id) => {
                self.arrangement.seen.push(self.stars[i].id.clone());
                true
            }
            _ => false,
        }
    }

    pub fn level(&self) -> Vec<usize> {
        self.inside(self.at)
    }

    pub fn index(&self) -> usize {
        self.last.get(&self.at).and_then(|s| self.level().iter().position(|i| i == s)).unwrap_or(0)
    }

    pub fn current(&self) -> Option<usize> {
        self.level().get(self.index()).copied()
    }

    /// From the top down to where the person is.
    pub fn path(&self) -> Vec<usize> {
        let mut path = vec![self.at];
        while path[0] != ROOT {
            path.insert(0, self.stars[path[0]].parent);
        }
        path
    }

    pub fn select(&mut self, star: usize) {
        self.last.insert(self.at, star);
    }

    /// False at the end of the level, where nothing moves.
    pub fn move_by(&mut self, step: isize) -> bool {
        let level = self.level();
        match self.index().checked_add_signed(step).and_then(|k| level.get(k)) {
            Some(&star) => {
                self.select(star);
                true
            }
            None => false,
        }
    }

    /// False on a star that holds nothing.
    pub fn go_in(&mut self) -> bool {
        match self.current() {
            Some(i) if self.holds(i) => {
                self.select(i);
                self.at = i;
                true
            }
            _ => false,
        }
    }

    /// Back out, onto the star the person came from. False at the top.
    pub fn go_out(&mut self) -> bool {
        self.go_to(self.stars[self.at].parent)
    }

    /// Back out to one of `path()`.
    pub fn go_to(&mut self, level: usize) -> bool {
        let path = self.path();
        match path.iter().position(|&p| p == level) {
            Some(k) if k + 1 < path.len() => {
                self.at = level;
                self.select(path[k + 1]);
                true
            }
            _ => false,
        }
    }

    /// Every star whose name holds `words`, best first: where the name starts with them, then where one of its words
    /// does, then anywhere; stars that rank alike keep the list's order. Hidden ones count too.
    pub fn matches(&self, words: &str) -> Vec<usize> {
        let words = words.trim().to_lowercase();
        if words.is_empty() {
            return Vec::new();
        }
        let rank = |s: &Star| {
            let name = s.name.to_lowercase();
            let at = name.find(&words)?;
            Some(if at == 0 { 0 } else if name[..at].ends_with(' ') { 1 } else { 2 })
        };
        let mut found: Vec<(u8, usize)> = (2..self.stars.len()).filter_map(|i| Some((rank(&self.stars[i])?, i))).collect();
        found.sort();
        found.into_iter().map(|(_, i)| i).collect()
    }

    /// Go to the star whose name holds `words`, best where it starts with them; hidden ones count too.
    pub fn find(&mut self, words: &str) -> Option<usize> {
        let star = *self.matches(words).first()?;
        Some(self.land(star))
    }

    /// Of the stars `words` finds, go to the one after the star the person is on (`step` 1) or before it (-1), going
    /// round; so of two stars with the same name the second can be reached too. From a star it does not find, the best.
    pub fn find_next(&mut self, words: &str, step: isize) -> Option<usize> {
        let all = self.matches(words);
        let first = *all.first()?;
        let here = self.current().and_then(|c| all.iter().position(|&i| i == c));
        let star = match here {
            Some(k) => all[(k as isize + step).rem_euclid(all.len() as isize) as usize],
            None => first,
        };
        Some(self.land(star))
    }

    /// Stand on `star`, in its own level.
    fn land(&mut self, star: usize) -> usize {
        self.at = self.stars[star].parent;
        // a hidden star, or one in a hidden area, shows only while arranging
        self.arranging |= self.is_hidden(star) || self.is_hidden(self.at) || self.is_hidden(self.stars[self.at].parent);
        self.select(star);
        star
    }

    pub fn shift(&mut self, step: isize) -> &'static str {
        const STUCK: &str = "It cannot move further that way.";
        let level = self.level();
        let from = self.index();
        let Some(to) = from.checked_add_signed(step).filter(|&k| k < level.len()) else { return STUCK };
        if level[from] == FAVOURITES || level[to] == FAVOURITES {
            return STUCK;
        }
        let (a, b) = (self.stars[level[from]].id.clone(), self.stars[level[to]].id.clone());
        self.select(level[from]);
        let shown = level.iter().filter(|&&i| i != FAVOURITES).map(|&i| self.stars[i].id.clone()).collect::<Vec<_>>();
        let id = self.stars[self.at].id.clone();
        let order = if self.at == FAVOURITES { &mut self.arrangement.favourites } else { self.arrangement.order.entry(id).or_default() };
        order.extend(shown.into_iter().filter(|s| !order.contains(s)).collect::<Vec<_>>());
        let (i, j) = (order.iter().position(|s| *s == a), order.iter().position(|s| *s == b));
        if let (Some(i), Some(j)) = (i, j) {
            order.swap(i, j);
        }
        ""
    }

    pub fn favourite(&mut self) -> String {
        let Some(i) = self.current() else { return String::new() };
        if self.holds(i) {
            return "Only a star that opens something can be a favourite.".into();
        }
        let id = self.stars[i].id.clone();
        if self.is_favourite(i) {
            self.arrangement.favourites.retain(|f| *f != id);
            if self.at == FAVOURITES && self.level().is_empty() {
                self.at = ROOT;
            }
            format!("{} is no longer a favourite.", self.stars[i].name)
        } else {
            self.arrangement.favourites.push(id);
            format!("{} is also under Favourites on the first level.", self.stars[i].name)
        }
    }

    pub fn hide(&mut self) -> &'static str {
        let Some(i) = self.current() else { return "" };
        if i == FAVOURITES {
            return "Favourites goes away when it is empty.";
        }
        if self.at == FAVOURITES {
            return "Hide it in its own area, or remove it from Favourites.";
        }
        if self.must_show(i) {
            return "Undo stays in reach, so this cannot be hidden.";
        }
        let id = self.stars[i].id.clone();
        self.select(i);
        if self.is_hidden(i) {
            self.arrangement.hidden.retain(|h| *h != id);
            "Shown again."
        } else {
            self.arrangement.hidden.push(id);
            "Hidden once you choose Done. Typing its name still finds it."
        }
    }

    pub fn reset(&mut self) -> &'static str {
        self.arrangement = Arrangement { seen: std::mem::take(&mut self.arrangement.seen), ..Default::default() };
        if self.at == FAVOURITES {
            self.at = ROOT;
        }
        "Back to how it came."
    }

    /// Stop arranging; hidden stars leave, and so does a level left empty.
    pub fn done(&mut self) {
        self.arranging = false;
        while self.at != ROOT && (self.level().is_empty() || self.is_hidden(self.at)) {
            self.at = self.stars[self.at].parent;
        }
    }

    /// The same place after the list was read again, as far as it still exists.
    pub fn resume(&mut self, before: &Sky) {
        self.arranging = before.arranging;
        for i in before.path().into_iter().skip(1).chain(before.current()) {
            let id = &before.stars[i].id;
            let Some(star) = self.level().into_iter().find(|&s| self.stars[s].id == *id) else { return };
            self.select(star);
            if i != before.current().unwrap_or(ROOT) && !self.go_in() {
                return;
            }
        }
    }
}
