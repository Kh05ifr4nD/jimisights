{
  perSystem =
    {
      rustPlatform,
      rustSrc,
      verus,
      ...
    }:
    let
      rustClippy = rustPlatform.buildRustPackage {
        auditable = false;
        buildPhase = ''
          runHook preBuild
          cargo clippy --offline --workspace --all-targets -- -D warnings
          runHook postBuild
        '';
        cargoLock.lockFile = ../Cargo.lock;
        doCheck = false;
        installPhase = ''
          runHook preInstall
          touch "$out"
          runHook postInstall
        '';
        pname = "jimisights-clippy";
        src = rustSrc;
        version = "0.1.0";
      };

      verusVerify = rustPlatform.buildRustPackage {
        auditable = false;
        buildPhase = ''
          runHook preBuild
          cargo verus focus --offline -p jimisights-core
          runHook postBuild
        '';
        cargoLock.lockFile = ../Cargo.lock;
        doCheck = false;
        installPhase = ''
          runHook preInstall
          touch "$out"
          runHook postInstall
        '';
        nativeBuildInputs = [ verus ];
        pname = "jimisights-verus";
        src = rustSrc;
        version = "0.1.0";
      };
    in
    {
      checks = {
        # keep-sorted start
        rust-clippy = rustClippy;
        verus-verify = verusVerify;
        # keep-sorted end
      };
    };
}
