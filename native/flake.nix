# Role: builds and runs the native Atlas starfield on NixOS: a dev shell with the Rust toolchain and
#   the libraries Bevy loads at run time, a package, and a `nix run` app.
# Contract: `nix develop` gives cargo, rustc and LD_LIBRARY_PATH for vulkan-loader, wayland, X11,
#   libxkbcommon, alsa and udev; `nix run . -- ARGS` builds and starts the app with ARGS.
# Invariant: nixpkgs is pinned to one revision here (see README.md for why and how to move it);
#   the Rust crates are pinned by Cargo.lock.
{
  description = "Atlas starfield, native (Bevy)";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/f13cc2263db2091fb4650f8029eb334455cbde33";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAll = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
      # rustc in this pin meets the workspace's rust-version, so the package takes the defaults.
      atlas = pkgs: pkgs.callPackage ./package.nix { };
    in
    {
      packages = forAll (pkgs: {
        default = atlas pkgs;
      });

      apps = forAll (pkgs: {
        default = {
          type = "app";
          program = "${self.packages.${pkgs.stdenv.hostPlatform.system}.default}/bin/atlas";
        };
      });

      devShells = forAll (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [ cargo rustc rustfmt clippy pkg-config ] ++ (atlas pkgs).runtimeLibs;
          LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath ((atlas pkgs).runtimeLibs);
        };
      });
    };
}
