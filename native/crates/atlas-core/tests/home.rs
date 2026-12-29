// Role: checks the first screen's levels: where each star lands, how a person moves, and what arranging can and
//   cannot do. Everything here is invented.

use atlas_core::home::*;
use atlas_core::launch::Listed;

const LEVELS: &str = r#"{"schema":"levels/1","covered":["snap-on","snap-off"],"areas":[
  {"id":"work","name":"Work","about":"Programs","items":[{"id":"barn","action":"open-barn","name":"Barn book"},{"id":"gone","action":"open-gone"}]},
  {"id":"care","name":"Care","items":[
    {"id":"health","action":"health"},
    {"id":"backups","name":"Backups","items":[{"id":"check","action":"check"},{"id":"copy","action":"copy"}]},
    {"id":"undo","action":"undo"}]},
  {"id":"empty","name":"Empty","items":[{"id":"nothing","name":"Nothing","items":[{"id":"x","action":"not-here"}]}]},
  {"id":"desktop","name":"Desktop","items":[{"id":"snap","action":"snap"},{"id":"arrange","name":"This screen"}]},
  {"id":"installed","action":"installed","name":"Installed"}]}"#;

fn rows(ids: &[&str]) -> Vec<Listed> {
    ids.iter().map(|id| Listed { id: id.to_string(), name: format!("The {id} task"), about: "A".into(), sudo: ["copy", "undo"].contains(id) }).collect()
}

fn all() -> Vec<Listed> {
    rows(&["open-barn", "installed", "health", "check", "copy", "undo", "snap", "snap-on", "snap-off"])
}

fn sky(arrangement: Arrangement) -> Sky {
    Sky::build(&all(), Some(&parse_levels(LEVELS).unwrap()), arrangement)
}

fn names(s: &Sky) -> Vec<&str> {
    s.level().into_iter().map(|i| s.stars[i].name.as_str()).collect()
}

fn on(s: &Sky) -> &str {
    &s.stars[s.current().unwrap()].name
}

#[test]
fn every_star_has_one_place_and_what_is_not_installed_has_none() {
    let mut s = sky(Arrangement::default());
    assert_eq!(names(&s), ["Work", "Care", "Desktop", "Installed"], "an area left empty is not shown");
    assert!(s.go_in());
    assert_eq!(names(&s), ["Barn book"]);
    assert!(s.go_out() && s.move_by(1) && s.go_in());
    assert_eq!(names(&s), ["The health task", "Backups", "The undo task"]);
    // a row nobody placed is still reachable, and a covered one is not listed twice
    let mut more = all();
    more.extend(rows(&["surprise"]));
    let s = Sky::build(&more, Some(&parse_levels(LEVELS).unwrap()), Arrangement::default());
    assert_eq!(names(&s).last(), Some(&"More"));
    assert_eq!(s.stars.iter().filter(|x| x.name.contains("snap-o")).count(), 0);
    // with no levels, the rows lie in one row, in their order
    assert_eq!(names(&Sky::build(&rows(&["b", "a"]), None, Arrangement::default())), ["The b task", "The a task"]);
}

#[test]
fn the_password_mark_and_what_opens_come_from_the_launcher_alone() {
    let s = sky(Arrangement::default());
    let offered: Vec<String> = all().into_iter().map(|r| r.id).collect();
    for star in &s.stars {
        assert!(star.action.as_ref().is_none_or(|a| offered.contains(a)));
        assert_eq!(star.sudo, matches!(star.action.as_deref(), Some("copy" | "undo")));
    }
    assert!(parse_levels(&LEVELS.replace(r#""id":"undo","#, r#""id":"undo","sudo":false,"#)).is_err());
}

#[test]
fn keys_move_along_in_and_out_and_out_lands_where_you_came_from() {
    let mut s = sky(Arrangement::default());
    assert!(!s.move_by(-1), "the row has ends");
    assert!(!s.go_out(), "nothing lies above the top");
    assert!(s.move_by(1) && s.go_in() && s.move_by(1) && s.go_in() && s.move_by(1));
    assert_eq!((on(&s), s.path().len()), ("The copy task", 3));
    assert!(!s.move_by(1) && !s.go_in());
    assert!(s.go_out());
    assert_eq!(on(&s), "Backups");
    assert!(s.go_out());
    assert_eq!(on(&s), "Care");
    assert!(s.go_in());
    assert_eq!(on(&s), "Backups", "going back in returns to where you were");
}

#[test]
fn an_arrangement_is_kept_and_new_stars_go_last_and_are_marked() {
    let mut s = sky(Arrangement::default());
    s.arranging = true;
    assert_eq!(s.shift(-1), "It cannot move further that way.");
    assert_eq!(s.shift(1), "");
    assert_eq!((names(&s), on(&s)), (vec!["Care", "Work", "Desktop", "Installed"], "Work"));
    let saved = serde_json::to_string(&s.arrangement).unwrap();
    let later = LEVELS.replace(r#"{"id":"empty""#, r#"{"id":"stock","name":"Stock","items":[{"id":"shelf","action":"shelf"}]},{"id":"empty""#);
    let mut more = all();
    more.extend(rows(&["shelf"]));
    let mut s = Sky::build(&more, Some(&parse_levels(&later).unwrap()), parse_arrangement(&saved).unwrap());
    assert_eq!(names(&s), ["Care", "Work", "Desktop", "Installed", "Stock"]);
    let stock = *s.level().last().unwrap();
    assert!(s.is_new(stock) && !s.is_new(s.level()[0]));
    s.select(stock);
    assert!(s.look() && s.is_new(stock), "something inside is still new");
    assert!(s.go_in() && s.look() && !s.look() && !s.is_new(stock));
    // a part that goes away and comes back finds its place
    let saved = serde_json::to_string(&s.arrangement).unwrap();
    let without = Sky::build(&rows(&["health", "undo"]), Some(&parse_levels(LEVELS).unwrap()), parse_arrangement(&saved).unwrap());
    assert_eq!(names(&without), ["Care", "Desktop"]);
    assert_eq!(without.arrangement.order, s.arrangement.order);
}

#[test]
fn undo_and_the_way_to_it_cannot_be_hidden_even_by_a_file() {
    let mut s = sky(Arrangement::default());
    s.arranging = true;
    s.move_by(1);
    assert!(s.hide().contains("Undo stays"));
    let file = r#"{"schema":"arrangement/1","hidden":["care","undo","work"]}"#;
    let mut s = sky(parse_arrangement(file).unwrap());
    assert_eq!(names(&s), ["Care", "Desktop", "Installed"]);
    s.go_in();
    assert!(names(&s).contains(&"The undo task"));
}

#[test]
fn a_hidden_star_is_still_found_and_a_favourite_still_shows() {
    let mut s = sky(Arrangement::default());
    s.go_in();
    s.arranging = true;
    assert!(s.favourite().contains("also under Favourites"));
    assert!(s.hide().starts_with("Hidden"));
    s.done();
    assert_eq!(s.at, ROOT, "a level left empty is left");
    assert_eq!(names(&s)[0], "Favourites");
    s.select(FAVOURITES);
    assert!(s.go_in());
    assert_eq!(names(&s), ["Barn book"]);
    assert!(s.find("BARN").is_some() && s.arranging);
    assert_eq!((on(&s), s.at != FAVOURITES), ("Barn book", true));
    assert!(s.hide().starts_with("Shown"));
    assert!(s.find("no such star").is_none() && s.find("  ").is_none());
    s.go_out();
    s.select(FAVOURITES);
    s.go_in();
    assert!(s.favourite().contains("no longer") && s.at == ROOT);
    assert!(!names(&s).contains(&"Favourites"));
    assert!(s.arrangement.order.is_empty());
}

#[test]
fn reading_the_list_again_keeps_the_place() {
    let mut s = sky(Arrangement::default());
    s.find("copy");
    let mut again = sky(s.arrangement.clone());
    again.resume(&s);
    assert_eq!((on(&again), again.path().len()), ("The copy task", 3));
    let mut fewer = Sky::build(&rows(&["health", "undo"]), Some(&parse_levels(LEVELS).unwrap()), s.arrangement.clone());
    fewer.resume(&s);
    assert_eq!(fewer.path().len(), 2);
}

#[test]
fn other_shapes_are_refused() {
    for bad in ["", "{}", r#"{"schema":"levels/2","areas":[]}"#, r#"{"schema":"levels/1","areas":[{"id":"a","name":"A"},{"id":"a","name":"B"}]}"#,
        r#"{"schema":"levels/1","areas":[{"id":"a","action":"x","items":[{"id":"b","action":"y"}]}]}"#,
        r#"{"schema":"levels/1","areas":[{"id":"a","items":[{"id":"b","items":[{"id":"c","items":[{"id":"d","action":"y"}]}]}]}]}"#] {
        assert!(parse_levels(bad).is_err(), "{bad}");
    }
    for bad in ["", "{}", r#"{"schema":"arrangement/2"}"#] {
        assert!(parse_arrangement(bad).is_err(), "{bad}");
    }
    assert_eq!(parse_arrangement(r#"{"schema":"arrangement/1","text":9}"#).unwrap().text, 2);
    let run = parse_arrangement(r#"{"schema":"arrangement/1","run":["x"]}"#).unwrap();
    assert_eq!(run, parse_arrangement(r#"{"schema":"arrangement/1"}"#).unwrap(), "there is no field that adds something to open");
    let odd = parse_arrangement(r#"{"schema":"arrangement/1","favourites":["barn"],"colours":"dawn","text":-1,"still":"yes"}"#).unwrap();
    assert_eq!((odd.favourites, odd.colours, odd.text, odd.still), (vec!["barn".to_string()], Colours::Night, 0, false), "an unknown look costs only itself");
    let hides = LEVELS.replace(r#""covered":["snap-on""#, r#""covered":["undo","snap-on""#).replace(r#",
    {"id":"undo","action":"undo"}"#, "");
    let s = Sky::build(&all(), Some(&parse_levels(&hides).unwrap()), Arrangement::default());
    assert!(s.stars.iter().any(|x| x.action.as_deref() == Some("undo") && x.keep), "no levels file takes Undo away");
    let later = parse_arrangement(r#"{"schema":"arrangement/1","favourites":["barn"],"from_later":[1]}"#).unwrap();
    assert_eq!(later.favourites, ["barn"], "an older version keeps what it knows of a later one's file");
}

#[test]
fn of_two_stars_with_one_name_typing_reaches_both() {
    // two areas each hold a star called "Barn book" (u3levelsk)
    let twice = LEVELS.replace(r#"{"id":"undo","action":"undo"}"#, r#"{"id":"undo","action":"undo"},{"id":"barn2","action":"health","name":"Barn book"}"#);
    let mut s = Sky::build(&all(), Some(&parse_levels(&twice).unwrap()), Arrangement::default());
    assert_eq!(s.matches("barn").len(), 2);
    let first = s.find("barn").unwrap();
    let second = s.find_next("barn", 1).unwrap();
    assert!(first != second && s.stars[first].name == s.stars[second].name, "the next one is the other Barn book");
    assert_eq!(s.current(), Some(second), "and the person is on it");
    assert_eq!(s.find_next("barn", 1), Some(first), "going round");
    assert_eq!(s.find_next("barn", -1), Some(second), "and back");
    assert_eq!(s.find("barn"), Some(first), "typing again starts from the best");
    assert!(s.find_next("no such star", 1).is_none() && s.find_next("  ", 1).is_none());
    // from a star the words do not find, the next is the best
    s.find("copy");
    assert_eq!(s.find_next("barn", 1), Some(first));
}
