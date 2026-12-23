// Role: parses the command line of the native Atlas app.
// Contract: `Args::parse(std::env::args())` returns the options or an error message naming the
//   unknown or malformed flag; `--help` text is `USAGE`.
// Invariant: every flag documented in USAGE is parsed here and nowhere else.

use std::path::PathBuf;

pub const USAGE: &str = "atlas [--kernels DIR] [--claim ID] [--os] [--reduced-motion] [--support] [--theme NAME] [--theme-settings FILE]
      [--actions FILE] [--launcher SOCKET] [--search TEXT] [--palette] [--machine]
      [--levels FILE] [--arrangement FILE]
      [--home [--title TEXT] [--software]]
      [--screenshot OUT.png [--zoom K] [--size WxH]] [--sweep OUT.csv]

  --kernels DIR       load every *.json in DIR (default: the bundled invented fixture)
  --claim ID          arrive at claim ID at level 3 with its card open
  --os                start in OS mode (private kernels and held rings)
  --reduced-motion    no parallax, no pulse, cuts instead of flights
  --support           start with the underground support layer on (U switches it)
  --theme NAME        default theme: galaxy or star-chart (the T key switches while running)
  --theme-settings F  your theme choices: default theme, by domain, by kernel, your own
                      star shapes (JSON, keyed by document id)
  --actions FILE      the node's actions list for the palette (default
                      /etc/research-os/actions.json)
  --launcher SOCKET   Research_OS's launcher (default $XDG_RUNTIME_DIR/research-os/launcher.sock);
                      Enter in the palette opens an action it allows
  --search TEXT       start with TEXT in the claim search box
  --machine           open This machine (M)
  --levels FILE       which area each of its stars sits in (default /etc/research-os/levels.json; with none, one row)
  --arrangement FILE  the person's own order, favourites and look, which it also writes (default
                      research-os/starfield.json in the configuration folder)
  --home              This machine is the whole app: no map behind it, still frames while idle; exits with 3
                      when the launcher offers nothing, and with 4 when only software can draw, so a caller
                      can open something else
                      (every start: 5 when no graphics driver can draw, 6 when there is no display)
  --title TEXT        what home calls this computer (default: This computer)
  --software          let home run where only software can draw, which is slow
  --palette           start with the command palette open (P opens and closes it)
  --screenshot OUT    render one settled frame to OUT and exit (with 1 when OUT cannot be written)
  --zoom K            camera zoom in screen pixels per world unit (with --screenshot)
  --size WxH          window size in logical pixels (default 1600x900)
  --sweep OUT.csv     text spike: sweep the zoom across all levels, log atlas memory and
                      frame time per frame to OUT.csv, save sample frames beside it, exit
  --quant-step S      text raster quantization step (default 1.25; for the spike)";

#[derive(Debug, Clone, Default)]
pub struct Args {
    pub kernels: Option<PathBuf>,
    pub claim: Option<String>,
    pub os: bool,
    pub reduced_motion: bool,
    pub support: bool,
    pub theme: Option<String>,
    pub theme_settings: Option<PathBuf>,
    pub actions: Option<PathBuf>,
    pub launcher: Option<PathBuf>,
    pub search: Option<String>,
    pub palette: bool,
    pub machine: bool,
    pub levels: Option<PathBuf>,
    pub arrangement: Option<PathBuf>,
    pub home: bool,
    pub title: Option<String>,
    pub software: bool,
    pub screenshot: Option<PathBuf>,
    pub zoom: Option<f32>,
    pub size: Option<(u32, u32)>,
    pub sweep: Option<PathBuf>,
    pub quant_step: Option<f32>,
}

impl Args {
    pub fn parse(mut it: impl Iterator<Item = String>) -> Result<Args, String> {
        let _exe = it.next();
        let mut a = Args::default();
        let need = |it: &mut dyn Iterator<Item = String>, flag: &str| it.next().ok_or_else(|| format!("{flag} needs a value"));
        while let Some(f) = it.next() {
            match f.as_str() {
                "--kernels" => a.kernels = Some(need(&mut it, &f)?.into()),
                "--claim" => a.claim = Some(need(&mut it, &f)?),
                "--os" => a.os = true,
                "--reduced-motion" => a.reduced_motion = true,
                "--support" => a.support = true,
                "--theme" => a.theme = Some(need(&mut it, &f)?),
                "--theme-settings" => a.theme_settings = Some(need(&mut it, &f)?.into()),
                "--actions" => a.actions = Some(need(&mut it, &f)?.into()),
                "--launcher" => a.launcher = Some(need(&mut it, &f)?.into()),
                "--search" => a.search = Some(need(&mut it, &f)?),
                "--machine" => a.machine = true,
                "--home" => a.home = true,
                "--levels" => a.levels = Some(need(&mut it, &f)?.into()),
                "--arrangement" => a.arrangement = Some(need(&mut it, &f)?.into()),
                "--title" => a.title = Some(need(&mut it, &f)?),
                "--software" => a.software = true,
                "--palette" => a.palette = true,
                "--screenshot" => a.screenshot = Some(need(&mut it, &f)?.into()),
                "--sweep" => a.sweep = Some(need(&mut it, &f)?.into()),
                "--quant-step" => {
                    let v = need(&mut it, &f)?;
                    let q: f32 = v.parse().map_err(|_| format!("--quant-step {v}: not a number"))?;
                    if !(q.is_finite() && q > 1.0) {
                        return Err(format!("--quant-step {v}: must be above 1"));
                    }
                    a.quant_step = Some(q);
                }
                "--zoom" => {
                    let v = need(&mut it, &f)?;
                    let z: f32 = v.parse().map_err(|_| format!("--zoom {v}: not a number"))?;
                    if !(z.is_finite() && z > 0.0) {
                        return Err(format!("--zoom {v}: must be positive"));
                    }
                    a.zoom = Some(z);
                }
                "--size" => {
                    let v = need(&mut it, &f)?;
                    let (w, h) = v.split_once('x').ok_or_else(|| format!("--size {v}: expected WxH"))?;
                    let w: u32 = w.parse().map_err(|_| format!("--size {v}: bad width"))?;
                    let h: u32 = h.parse().map_err(|_| format!("--size {v}: bad height"))?;
                    a.size = Some((w.max(200), h.max(200)));
                }
                "--help" | "-h" => return Err(USAGE.to_string()),
                other => return Err(format!("unknown argument {other}\n\n{USAGE}")),
            }
        }
        // home has no map, so a flag that needs one is a mistake, said rather than ignored
        if a.home && (a.kernels.is_some() || a.claim.is_some() || a.os || a.support || a.palette || a.search.is_some() || a.sweep.is_some()) {
            return Err("--home has no map: leave out --kernels, --claim, --os, --support, --palette, --search and --sweep".into());
        }
        if !a.home && (a.title.is_some() || a.software) {
            return Err("--title and --software belong to --home".into());
        }
        Ok(a)
    }
}
