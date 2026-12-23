// Role: the engine-free core of the Atlas starfield: kernel format, deterministic layout, zoom
//   rules and lenses, shared by the native app and any future web build.
// Contract: no dependency on a windowing, GPU or filesystem crate; callers hand in text and font
//   bytes, and read back data.
// Invariant: everything here is deterministic for the same inputs.

pub mod camera;
pub mod commands;
pub mod home;
pub mod kernel;
pub mod launch;
pub mod layout;
pub mod search;
pub mod state;
pub mod text;
pub mod world;
pub mod zoom;

/// Where kernels come from. The native app reads a directory and dropped files; a web build would
/// implement this over fetch or a file input.
pub trait KernelSource {
    /// (source name, file text) for every kernel available now, in a deterministic order.
    fn list(&mut self) -> Vec<(String, Result<String, String>)>;
}
