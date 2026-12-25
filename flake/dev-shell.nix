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
    let
      devToolchain = rustToolchain.override (prev: {
        extensions = (prev.extensions or [ ]) ++ [
          "rust-analyzer"
          "rust-src"
        ];
      });
    in
    {
      devShells.default = pkgs.mkShell {
        name = "jimisights";
        packages = [
          devToolchain
          verus
          verusfmt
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
