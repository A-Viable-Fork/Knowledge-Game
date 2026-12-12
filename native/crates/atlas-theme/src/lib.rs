// Role: the theme layer of the Atlas starfield. Placement belongs to atlas-core and is the same in
//   every theme; a theme adds ornament (deterministic decoration computed from a finished layout)
//   and a skin (colours, star shapes and motion, held as data).
// Contract: engine-free like atlas-core; no windowing, GPU or filesystem crate. Ornament functions
//   take `&GalaxyLayout` and return points, so a theme cannot move a node. Themes see a claim only
//   as a `ClaimState` and a held flag, through `StarInput`.
// Invariant: two galaxies drawn in different themes sit exactly where they would in one theme.

//! A theme's ornament reads the layout and cannot change it:
//!
//! ```
//! use atlas_core::layout::GalaxyLayout;
//! let _ok: atlas_theme::OrnamentFn = |_l: &GalaxyLayout, _id: &str| Vec::new();
//! ```
//!
//! so an ornament that asks to change the layout does not compile (T1):
//!
//! ```compile_fail
//! use atlas_core::layout::GalaxyLayout;
//! let _bad: atlas_theme::OrnamentFn = |l: &mut GalaxyLayout, _id: &str| { l.radius = 0.0; Vec::new() };
//! ```

pub mod conformance;
pub mod glow;
pub mod islands;
pub mod land_mesh;
pub mod marks;
pub mod ornament;
pub mod registry;
pub mod resolve;
pub mod shapes;
pub mod support;
pub mod tokens;

pub use ornament::OrnamentFn;
pub use registry::Registry;
pub use resolve::{Settings, resolve};
pub use shapes::Shape;
pub use tokens::{Colour, Render, StarInput, StateName, Theme, Tonemap};
