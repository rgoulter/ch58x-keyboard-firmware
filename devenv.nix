{ pkgs, inputs, ... }:

let
  rustPkgs = pkgs.extend inputs.rust-overlay.overlays.default;
  rust = rustPkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
in
{
  packages = [
    rust
    pkgs.stdenv.cc
    pkgs.coreutils
    pkgs.git
    pkgs.just
    pkgs.nickel
    pkgs.python3
  ];
}
