{
  perSystem =
    {
      clippySrc,
      rustPlatform,
      rustSrc,
      verus,
      workspaceVersion,
      ...
    }:
    let
      mkRustCheck =
        {
          buildPhase,
          nativeBuildInputs ? [ ],
          pname,
          src,
        }:
        rustPlatform.buildRustPackage {
          auditable = false;
          inherit
            buildPhase
            nativeBuildInputs
            pname
            src
            ;
          cargoLock.lockFile = ../Cargo.lock;
          doCheck = false;
          dontFixup = true;
          installPhase = ''
            runHook preInstall
            touch "$out"
            runHook postInstall
          '';
          version = workspaceVersion;
        };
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
