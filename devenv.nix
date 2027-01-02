{ pkgs, ... }:

{
  languages.rust = {
    enable = true;
    toolchainFile = ./rust-toolchain.toml;
  };
  # Rust needs a host compiler, not the full C development environment.
  languages.c.enable = false;
  languages.shell.enable = true;
  languages.nix.enable = true;
  languages.python.enable = true;

  packages = [
    pkgs.stdenv.cc
    pkgs.coreutils
    pkgs.git
    pkgs.just
    pkgs.nickel
  ] ++ [
    pkgs.nls
    pkgs.taplo
    pkgs.yaml-language-server
  ];
}
