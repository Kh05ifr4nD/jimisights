{
  perSystem =
    {
      config,
      lib,
      mkRustPackage,
      rustSrc,
      ...
    }:
    {
      packages = {
        default = config.packages.jimisights;
        jimisights = mkRustPackage {
          RUSTFLAGS = "-C link-arg=-Wl,-x";
          meta = {
            license = lib.licenses.agpl3Plus;
            mainProgram = "jimisights";
          };
          pname = "jimisights";
          src = rustSrc;
        };
      };
    };
}
