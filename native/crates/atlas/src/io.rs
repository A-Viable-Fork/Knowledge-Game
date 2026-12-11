// Role: native kernel sources: a directory of kernel files, a single dropped file, and the bundled
//   invented fixture. The core reads kernels only through `atlas_core::KernelSource`, so a web
//   build can supply its own source.
// Contract: `DirSource::list` returns every `*.json` in the directory sorted by file name, each
//   with its text or the read error; `FileSource` does the same for one path.
// Invariant: a read failure becomes an entry with an error, never a panic.

use atlas_core::KernelSource;
use std::path::PathBuf;

pub const FIXTURE_NAME: &str = "sample-kernel-invented.json";
pub const FIXTURE: &str = include_str!("../../../assets/kernels/sample-kernel-invented.json");

pub struct BundledSource;

impl KernelSource for BundledSource {
    fn list(&mut self) -> Vec<(String, Result<String, String>)> {
        vec![(FIXTURE_NAME.to_string(), Ok(FIXTURE.to_string()))]
    }
}

pub struct DirSource(pub PathBuf);

impl KernelSource for DirSource {
    fn list(&mut self) -> Vec<(String, Result<String, String>)> {
        let rd = match std::fs::read_dir(&self.0) {
            Ok(rd) => rd,
            Err(e) => return vec![(self.0.display().to_string(), Err(format!("cannot read directory: {e}")))],
        };
        let mut paths: Vec<PathBuf> = rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        paths.sort();
        paths.into_iter().map(|p| FileSource(p).read()).collect()
    }
}

pub struct FileSource(pub PathBuf);

impl FileSource {
    fn read(&self) -> (String, Result<String, String>) {
        let name = self.0.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| self.0.display().to_string());
        (name, std::fs::read_to_string(&self.0).map_err(|e| format!("cannot read file: {e}")))
    }
}

impl KernelSource for FileSource {
    fn list(&mut self) -> Vec<(String, Result<String, String>)> {
        vec![self.read()]
    }
}
