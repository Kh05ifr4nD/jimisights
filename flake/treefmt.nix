{
  perSystem =
    {
      lib,
      pkgs,
      rustToolchain,
      verusfmt,
      ...
    }:
    let
      verusfmtCheckWrite = pkgs.writeShellApplication {
        name = "jimisights-verusfmt";
        runtimeInputs = [ verusfmt ];
        text = ''
          for f in "$@"; do
            if ! verusfmt --edition 2024 --check "$f" >/dev/null 2>&1; then
              verusfmt --edition 2024 "$f"
            fi
          done
        '';
      };
    in
    {
      treefmt = {
        programs = {
          # keep-sorted start block=yes
          "rumdl-format".enable = true;
          deadnix.enable = true;
          keep-sorted.enable = true;
          nixfmt = {
            enable = true;
            strict = true;
          };
          rustfmt = {
            enable = true;
            package = rustToolchain;
          };
          statix.enable = true;
          tombi.enable = true;
          # keep-sorted end
        };
        projectRootFile = "flake.nix";
        settings = {
          formatter = {
            # keep-sorted start block=yes
            keep-sorted.priority = -1;
            nixfmt.priority = 1;
            rustfmt = {
              excludes = [ "crates/jimisights-core/src/*.rs" ];
              priority = 1;
            };
            tombi.options = lib.mkAfter [ "--quiet" ];
            verusfmt = {
              command = lib.getExe verusfmtCheckWrite;
              includes = [ "crates/jimisights-core/src/*.rs" ];
              priority = 1;
            };
            # keep-sorted end
          };
          global.excludes = [
            # keep-sorted start
            "**/.gitignore"
            "*.patch"
            ".build*/**"
            ".pre-commit-config.yaml"
            ".rumdl_cache/**"
            "Cargo.lock"
            "flake.lock"
            "target/**"
            # keep-sorted end
          ];
        };
      };
    };
}
