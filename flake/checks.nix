{
  perSystem =
    {
      clippySrc,
      mkRustPackage,
      rustSrc,
      verus,
      ...
    }:
    let
      mkRustCheck =
        args:
        mkRustPackage (
          {
            dontFixup = true;
            installPhase = ''
              runHook preInstall
              touch "$out"
              runHook postInstall
            '';
          }
          // args
        );
    in
    {
      checks = {
        clippy = mkRustCheck {
          buildPhase = ''
            runHook preBuild
            cargo clippy --offline --workspace --all-targets -- -D warnings
            runHook postBuild
          '';
          pname = "jimisights-clippy";
          src = clippySrc;
        };
        verus = mkRustCheck {
          buildPhase = ''
            runHook preBuild
            cargo verus focus --offline -p jimisights-core
            runHook postBuild
          '';
          nativeBuildInputs = [ verus ];
          pname = "jimisights-verus";
          src = rustSrc;
        };
      };
    };
}
