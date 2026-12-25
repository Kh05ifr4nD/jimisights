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
      verusCoreFiles = [ "crates/jimisights-core/src/*.rs" ];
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
          deadnix.enable = true;
          nixfmt = {
            enable = true;
            strict = true;
          };
          rustfmt = {
            enable = true;
            package = rustToolchain;
          };
          tombi.enable = true;
        };
        settings.formatter = {
          nixfmt.priority = 1;
          rustfmt.excludes = verusCoreFiles;
          tombi.options = lib.mkAfter [ "--quiet" ];
          verusfmt = {
            command = lib.getExe verusfmtWrapper;
            includes = verusCoreFiles;
          };
        };
      };
    };
}
