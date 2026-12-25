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
