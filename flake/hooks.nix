{
  perSystem =
    {
      config,
      lib,
      pkgs,
      ...
    }:
    {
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
          check-merge-conflicts.enable = true;
          commit-msg = {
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
          deadnix.enable = true;
          end-of-file-fixer.enable = true;
          rumdl.enable = true;
          source-max-lines = {
            args = [
              "ENDFILE { if (FNR > 1024) { printf \"%s: %d lines (limit 1024)\\n\", FILENAME, FNR; rc = 1 } } END { exit rc }"
            ];
            enable = true;
            entry = "${pkgs.gawk}/bin/awk";
            files = "\\.(nix|rs)$";
            name = "source-max-lines";
          };
          statix = {
            enable = true;
            entry = "${pkgs.writeShellScript "statix-check-files" ''
              set -eu
              status=0
              for file in "$@"; do
                ${lib.getExe pkgs.statix} check "$file" || status=$?
              done
              exit "$status"
            ''}";
            pass_filenames = true;
          };
          tombi = {
            enable = true;
            entry = "${pkgs.tombi}/bin/tombi lint --offline --quiet";
            files = "\\.toml$";
          };
          treefmt = {
            enable = true;
            packageOverrides.treefmt = config.treefmt.build.wrapper;
          };
          trim-trailing-whitespace.enable = true;
          # keep-sorted end
        };
      };
    };
}
