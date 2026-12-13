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
      # Libraries Bevy and winit open at run time (dlopen), so they go on LD_LIBRARY_PATH.
      runtimeLibs = pkgs: with pkgs; [
        vulkan-loader
        wayland
        libxkbcommon
        alsa-lib
        udev
        libx11
        libxcursor
        libxi
        libxrandr
      ];
    in
    {
      packages = forAll (pkgs: {
        default = pkgs.rustPlatform.buildRustPackage {
          pname = "atlas";
          version = "0.1.0";
          src = ./.;
          cargoLock.lockFile = ./Cargo.lock;
          nativeBuildInputs = [ pkgs.pkg-config pkgs.makeWrapper ];
          buildInputs = runtimeLibs pkgs;
          cargoBuildFlags = [ "-p" "atlas" ];
          # The command contract is shared with the web app, one level above native/.
          preCheck = ''
            mkdir -p ../design
            cp ${../design/contract.json} ../design/contract.json
          '';
          cargoTestFlags = [ "-p" "atlas-core" "-p" "atlas" ];
          postFixup = ''
            wrapProgram $out/bin/atlas \
              --prefix LD_LIBRARY_PATH : ${pkgs.lib.makeLibraryPath (runtimeLibs pkgs)}
          '';
          meta.mainProgram = "atlas";
        };
      });

      apps = forAll (pkgs: {
        default = {
          type = "app";
          program = "${self.packages.${pkgs.stdenv.hostPlatform.system}.default}/bin/atlas";
        };
      });

      devShells = forAll (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [ cargo rustc rustfmt clippy pkg-config ] ++ runtimeLibs pkgs;
          LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (runtimeLibs pkgs);
        };
      });
    };
}
