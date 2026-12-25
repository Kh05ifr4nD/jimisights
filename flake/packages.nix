{
  perSystem =
    {
      config,
      lib,
      rustPlatform,
      rustSrc,
      workspaceVersion,
      ...
    }:
    {
      packages = {
        default = config.packages.jimisights;
        jimisights = rustPlatform.buildRustPackage {
          auditable = false;
          cargoLock.lockFile = ../Cargo.lock;
          doCheck = false;
          meta = {
            license = lib.licenses.agpl3Plus;
            mainProgram = "jimisights";
          };
          pname = "jimisights";
          src = rustSrc;
          version = workspaceVersion;
        };
      };
    };
}
