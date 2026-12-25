{
  perSystem =
    {
      config,
      pkgs,
      rustToolchain,
      verus,
      verusfmt,
      ...
    }:
    {
      devShells.default = pkgs.mkShell {
        name = "jimisights";
        packages = [
          # keep-sorted start
          config.treefmt.build.wrapper
          pkgs.nix-fast-build
          pkgs.ripgrep
          rustToolchain
          verus
          verusfmt
          # keep-sorted end
        ]
        ++ config.pre-commit.settings.enabledPackages;
        shellHook = ''
          {
            ${config.pre-commit.shellHook}
          } 1>&2
        '';
      };
    };
}
