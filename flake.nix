{
  description = "carina-provider-r2: a Carina provider that manages Cloudflare R2";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-parts.url = "github:hercules-ci/flake-parts";
    treefmt-nix = {
      url = "github:numtide/treefmt-nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    inputs:
    inputs.flake-parts.lib.mkFlake { inherit inputs; } {
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "aarch64-darwin"
      ];

      imports = [ inputs.treefmt-nix.flakeModule ];

      perSystem =
        {
          config,
          pkgs,
          system,
          ...
        }:
        let
          # AIDEV-NOTE: nixpkgs' rustc has no wasm32-wasip2 standard library, and the
          # provider must build with the exact version in .github/wasm-toolchain, so the
          # toolchain comes from rust-toolchain.toml through rust-overlay.
          toolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
        in
        {
          _module.args.pkgs = import inputs.nixpkgs {
            inherit system;
            overlays = [ inputs.rust-overlay.overlays.default ];
          };

          devShells.default = pkgs.mkShell {
            inputsFrom = [ config.treefmt.build.devShell ];
            packages = [
              toolchain
              pkgs.cargo-deny
              pkgs.just
              pkgs.ripgrep
              pkgs.typos
              pkgs.zizmor
            ];
          };

          treefmt = {
            projectRootFile = "flake.nix";
            programs = {
              nixfmt.enable = true;
              statix.enable = true;
              deadnix.enable = true;
              just.enable = true;
              actionlint.enable = true;
              rustfmt = {
                enable = true;
                edition = "2024";
                package = toolchain;
              };
              taplo.enable = true;
              oxfmt.enable = true;
            };
          };
        };
    };
}
