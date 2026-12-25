{
  perSystem =
    {
      lib,
      pkgs,
      rustToolchain,
      verusfmt,
      workspaceEdition,
      ...
    }:
    let
      verusCoreFiles = [
        "crates/jimisights-core/src/*.rs"
        "crates/jimisights-core/src/**/*.rs"
      ];
      verusfmtWrapper = pkgs.writeShellApplication {
        name = "verusfmt-wrapper";
        runtimeInputs = [ verusfmt ];
        text = ''
          for f in "$@"; do
            if ! verusfmt --edition ${workspaceEdition} --check "$f" >/dev/null 2>&1; then
              verusfmt --edition ${workspaceEdition} "$f"
            fi
          done
        '';
      };
    in
    {
      treefmt = {
        flakeCheck = false;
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
              excludes = verusCoreFiles;
              priority = 1;
            };
            tombi.options = lib.mkAfter [ "--quiet" ];
            verusfmt = {
              command = lib.getExe verusfmtWrapper;
              includes = verusCoreFiles;
              priority = 1;
            };
            # keep-sorted end
          };
          global.excludes = [
            # keep-sorted start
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
