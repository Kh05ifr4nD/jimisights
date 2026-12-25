{
  perSystem = { lib, pkgs, ... }: {
    pre-commit.settings = {
      excludes = [
        # keep-sorted start
        "\\.patch$"
        "^Cargo\\.lock$"
        "^\\.build"
        "^\\.pre-commit-config\\.yaml$"
        "^\\.rumdl_cache/"
        "^flake\\.lock$"
        "^target/"
        # keep-sorted end
      ];
      hooks = {
        # keep-sorted start block=yes
        add-dco = {
          enable = true;
          entry = lib.getExe (
            pkgs.writeShellApplication {
              name = "add-dco";
              runtimeInputs = [ pkgs.git ];
              text = ''
                ident=$(git var GIT_COMMITTER_IDENT)
                signoff="''${ident%%> *}>"
                git interpret-trailers --in-place --if-exists doNothing \
                  --trailer "Signed-off-by: $signoff" "$1"
              '';
            }
          );
          name = "add-dco";
          stages = [ "commit-msg" ];
        };
        check-merge-conflicts.enable = true;
        end-of-file-fixer.enable = true;
        rumdl.enable = true;
        source-max-lines = {
          args = [
            "ENDFILE { if (FNR > 1024) { printf \"%s: %d lines (limit 1024)\\n\", FILENAME, FNR; rc = 1 } } END { exit rc }"
          ];
          enable = true;
          entry = lib.getExe pkgs.gawk;
          files = "\\.(nix|rs)$";
          name = "source-max-lines";
        };
        statix = {
          enable = true;
          entry = lib.getExe (
            pkgs.writeShellApplication {
              name = "statix-check";
              runtimeInputs = [ pkgs.statix ];
              text = ''
                status=0
                for file in "$@"; do
                  statix check "$file" || status=$?
                done
                exit "$status"
              '';
            }
          );
          pass_filenames = true;
        };
        tombi = {
          enable = true;
          entry = "${lib.getExe pkgs.tombi} lint --offline --quiet";
          files = "\\.toml$";
        };
        treefmt.enable = true;
        trim-trailing-whitespace.enable = true;
        # keep-sorted end
      };
    };
  };
}
