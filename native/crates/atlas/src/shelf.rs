// Role: the first screen's two files: the levels a computer declares, and one person's arrangement of them.
// Contract: `levels()` reads `--levels`, or LEVELS_PATH; no file there means one row of stars, and an unreadable one
//   means the same with a note. `arrangement()` reads `--arrangement`, or the person's own file; `save` writes it
//   whole or not at all and returns the reason when it cannot.
// Invariant: these are the only files the first screen touches, and the arrangement is the only one it writes. An
//   arrangement that could not be read is set aside beside it, never written over. Neither file can hold the screen:
//   only an ordinary file of at most LIMIT bytes is read, and opening one never waits.

use atlas_core::home::{Arrangement, Levels, parse_arrangement, parse_levels};
use std::io::{Error, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

const LEVELS_PATH: &str = "/etc/research-os/levels.json";
/// Far more than either file needs: a thousand stars take under a tenth of it.
const LIMIT: u64 = 1 << 20;

/// A small ordinary file's text. A pipe would wait for a writer and a device may never end, so both are refused.
fn read(path: &Path) -> std::io::Result<String> {
    let mut options = std::fs::File::options();
    options.read(true);
    #[cfg(target_os = "linux")]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, 0o4000); // O_NONBLOCK, so a pipe opens at once
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(Error::other("it is not an ordinary file"));
    }
    let mut text = String::new();
    // the size is counted while reading, since some files report none
    if file.take(LIMIT + 1).read_to_string(&mut text)? as u64 > LIMIT {
        return Err(Error::other("it is too large"));
    }
    Ok(text)
}

#[derive(Debug, Clone, Default)]
pub struct Shelf {
    pub levels: Option<PathBuf>,
    pub arrangement: Option<PathBuf>,
}

impl Shelf {
    /// What the flags name, else where Research_OS writes the levels and the person's own configuration folder.
    pub fn new(levels: Option<PathBuf>, arrangement: Option<PathBuf>) -> Shelf {
        let folder = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
        let folder = folder.or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".config")));
        Shelf { levels: levels.or_else(|| Some(LEVELS_PATH.into())), arrangement: arrangement.or_else(|| folder.map(|f| f.join("research-os/starfield.json"))) }
    }

    pub fn levels(&self) -> (Option<Levels>, Option<String>) {
        let Some(path) = &self.levels else { return (None, None) };
        match read(path) {
            Ok(text) => match parse_levels(&text) {
                Ok(l) => (Some(l), None),
                Err(e) => (None, Some(format!("Every star is in one row, because {} could not be used: {e}", path.display()))),
            },
            Err(e) if e.kind() == ErrorKind::NotFound => (None, None),
            Err(e) => (None, Some(format!("Every star is in one row, because {} could not be read: {e}", path.display()))),
        }
    }

    pub fn arrangement(&self) -> (Arrangement, Option<String>) {
        let Some(path) = &self.arrangement else { return Default::default() };
        let why = match read(path) {
            Ok(text) => match parse_arrangement(&text) {
                Ok(a) => return (a, None),
                Err(e) => e,
            },
            Err(e) if e.kind() == ErrorKind::NotFound => return Default::default(),
            Err(e) => e.to_string(),
        };
        let aside = path.with_extension("unreadable.json");
        let kept = std::fs::rename(path, &aside).map(|()| format!("It is kept as {}.", aside.display())).unwrap_or_default();
        (Arrangement::default(), Some(format!("Your arrangement could not be used ({why}), so this is how it came. {kept}")))
    }

    pub fn save(&self, arrangement: &Arrangement) -> Result<(), String> {
        let Some(path) = &self.arrangement else { return Ok(()) };
        let write = || -> std::io::Result<()> {
            // through a link, so a person who keeps this file elsewhere keeps it there
            let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.clone());
            if let Some(folder) = path.parent() {
                std::fs::create_dir_all(folder)?;
            }
            let new = path.with_extension(format!("{}.new", std::process::id()));
            let done = std::fs::File::create(&new)
                .and_then(|mut f| {
                    f.write_all(serde_json::to_string_pretty(arrangement).map_err(std::io::Error::other)?.as_bytes())?;
                    f.sync_all()
                })
                .and_then(|()| std::fs::rename(&new, &path));
            if done.is_err() {
                let _ = std::fs::remove_file(&new);
            }
            done
        };
        write().map_err(|e| format!("Your arrangement could not be saved in {}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arrangement_is_saved_whole_and_an_unreadable_one_is_set_aside() {
        let dir = std::env::temp_dir().join(format!("atlas-shelf-{}", std::process::id()));
        let shelf = Shelf { levels: Some(dir.join("levels.json")), arrangement: Some(dir.join("deep/starfield.json")) };
        assert_eq!((shelf.levels(), shelf.arrangement()), ((None, None), (Arrangement::default(), None)));
        let mut mine = Arrangement::default();
        mine.favourites.push("barn".into());
        shelf.save(&mine).unwrap();
        assert_eq!(shelf.arrangement(), (mine.clone(), None));
        assert_eq!(std::fs::read_dir(dir.join("deep")).unwrap().count(), 1, "nothing left beside it");
        std::fs::write(dir.join("deep/starfield.json"), "half a fi").unwrap();
        let (a, note) = shelf.arrangement();
        assert!(a == Arrangement::default() && note.unwrap().contains("unreadable.json"));
        assert_eq!(std::fs::read_to_string(dir.join("deep/starfield.unreadable.json")).unwrap(), "half a fi");
        std::fs::write(dir.join("levels.json"), "{}").unwrap();
        assert!(shelf.levels().1.unwrap().contains("in one row"));
        // a place that cannot be written says so
        let blocked = Shelf { arrangement: Some(dir.join("levels.json/x.json")), levels: None };
        assert!(blocked.save(&mine).unwrap_err().contains("could not be saved"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_pipe_a_device_or_a_huge_file_never_holds_the_screen() {
        let dir = std::env::temp_dir().join(format!("atlas-shelf-odd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (mine, pipe) = (dir.join("starfield.json"), dir.join("pipe"));
        assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
        std::fs::write(dir.join("huge"), " ".repeat(LIMIT as usize + 1)).unwrap();
        let (told, heard) = std::sync::mpsc::channel();
        let odd = [pipe, "/dev/zero".into(), dir.join("huge"), dir.clone()];
        // on a thread of its own, so waiting forever fails the test instead of stopping it
        std::thread::spawn(move || {
            for target in odd {
                std::os::unix::fs::symlink(&target, &mine).unwrap();
                let shelf = Shelf { levels: Some(target.clone()), arrangement: Some(mine.clone()) };
                let (levels, arrangement) = (shelf.levels(), shelf.arrangement());
                told.send((target, levels, arrangement, shelf.save(&Arrangement::default()), std::fs::remove_file(&mine).is_ok())).unwrap();
            }
        });
        for _ in 0..4 {
            let (target, levels, (a, note), saved, removed) = heard.recv_timeout(std::time::Duration::from_secs(20)).expect("it waited");
            assert!(levels.0.is_none() && levels.1.unwrap().contains("in one row"), "{target:?}");
            assert!(a == Arrangement::default() && note.unwrap().contains("It is kept as"), "{target:?}");
            assert!(saved.is_ok() && removed, "{target:?}: a new arrangement can be saved after it");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
