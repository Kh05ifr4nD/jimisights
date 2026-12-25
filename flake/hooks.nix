{
  perSystem = { lib, pkgs, ... }: {
    pre-commit.settings = {
      excludes = [ "\\.lock$" ];
      hooks = {
        add-dco = {
          enable = true;
          entry = lib.getExe (
            pkgs.writeShellApplication {
              name = "add-dco";
              runtimeInputs = [ pkgs.gitMinimal ];
              text = ''
                ident=$(git var GIT_COMMITTER_IDENT)
                signoff="''${ident%%> *}>"
                git interpret-trailers --in-place --if-exists doNothing \
                  --trailer "Signed-off-by: $signoff" "$1"
              '';
            }
          );
          stages = [ "commit-msg" ];
        };
        check-merge-conflicts.enable = true;
        end-of-file-fixer.enable = true;
        source-max-lines = {
          args = [
            "ENDFILE { if (FNR > 1024) { printf \"%s: %d lines (limit 1024)\\n\", FILENAME, FNR; rc = 1 } } END { exit rc }"
          ];
          enable = true;
          entry = lib.getExe pkgs.gawk;
          files = "\\.(nix|rs)$";
        };
        statix.enable = true;
        tombi = {
          enable = true;
          entry = "${lib.getExe pkgs.tombi} lint --offline --quiet";
          files = "\\.toml$";
        };
        treefmt.enable = true;
        trim-trailing-whitespace.enable = true;
      };
    };
  };
}
