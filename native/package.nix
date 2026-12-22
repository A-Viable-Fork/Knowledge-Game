# Role: the native Atlas as one Nix package, for this flake and for a machine that builds it from its own nixpkgs.
# Contract: callPackage ./package.nix { }. It needs rustc 1.97.1 or newer (Cargo.toml's rust-version); where a
#   nixpkgs' default is older, pass one it also carries: { rustPlatform = rustPackages_1_98.rustPlatform; }.
#   `runTests = false` skips the tests, for a machine that only wants the app. The folder beside native/ that it
#   reads is design/ (contract.json), and only for the tests.
# Invariant: crates come from Cargo.lock alone; the licences of the app and of its fonts ship with it.
{ lib, rustPlatform, pkg-config, makeWrapper, vulkan-loader, wayland, libxkbcommon, alsa-lib, udev, libx11, libxcursor, libxi, libxrandr, runTests ? true }:
let
  # Libraries Bevy and winit open at run time (dlopen), so they go on LD_LIBRARY_PATH.
  runtimeLibs = [ vulkan-loader wayland libxkbcommon alsa-lib udev libx11 libxcursor libxi libxrandr ];
in
rustPlatform.buildRustPackage {
  pname = "atlas";
  version = "0.1.0";
  src = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [ ./Cargo.toml ./Cargo.lock ./crates ./assets ];
  };
  cargoLock.lockFile = ./Cargo.lock;
  nativeBuildInputs = [ pkg-config makeWrapper ];
  buildInputs = runtimeLibs;
  cargoBuildFlags = [ "-p" "atlas" ];
  doCheck = runTests;
  # The command contract is shared with the web app, one level above native/.
  preCheck = ''
    mkdir -p ../design
    cp ${../design/contract.json} ../design/contract.json
  '';
  cargoTestFlags = [ "-p" "atlas-core" "-p" "atlas" ];
  postFixup = ''
    install -Dm444 ${../LICENSE} $out/share/licenses/atlas/LICENSE
    install -Dm444 assets/fonts/OFL.txt $out/share/licenses/atlas/OFL.txt
    wrapProgram $out/bin/atlas --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath runtimeLibs}
  '';
  passthru = { inherit runtimeLibs; };
  meta = { mainProgram = "atlas"; license = lib.licenses.gpl3Only; platforms = lib.platforms.linux; };
}
