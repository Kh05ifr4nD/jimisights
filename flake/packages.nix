{
  perSystem =
    {
      config,
      rustPlatform,
      rustSrc,
      ...
    }:
    {
      packages = {
        # keep-sorted start block=yes
        default = config.packages.jimisights;
        jimisights = rustPlatform.buildRustPackage {
          cargoLock.lockFile = ../Cargo.lock;
          doCheck = false;
          meta.mainProgram = "jimisights";
          pname = "jimisights";
          src = rustSrc;
          version = "0.1.0";
        };
        # keep-sorted end
      };
    };
}
