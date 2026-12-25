{
  perSystem =
    {
      lib,
      pkgs,
      rustToolchain,
      ...
    }:
    let
      rustBinPath = lib.makeBinPath [ rustToolchain ];
      mkPrebuilt =
        args:
        pkgs.stdenvNoCC.mkDerivation (
          {
            dontBuild = true;
            dontConfigure = true;
            dontStrip = true;
            dontUnpack = true;
            meta = {
              mainProgram = args.pname;
              platforms = [ "aarch64-darwin" ];
            };
          }
          // args
        );

      verusVersion = "0.2026.12.20.7c69201";
      verus = mkPrebuilt {
        installPhase = ''
          runHook preInstall
          mkdir -p "$out/libexec/verus" "$out/bin"
          cp -r "$src"/* "$out/libexec/verus/"
          chmod -R u+w "$out/libexec/verus"
          chmod +x "$out/libexec/verus"/{verus,cargo-verus,rust_verify,z3}
          install_name_tool -add_rpath "${rustToolchain}/lib" "$out/libexec/verus/rust_verify"
          for bin in verus cargo-verus; do
            makeWrapper "$out/libexec/verus/$bin" "$out/bin/$bin" \
              --prefix PATH : "${rustBinPath}:$out/libexec/verus" \
              --set VERUS_USE_RUSTUP 0 \
              --set VERUS_Z3_PATH "$out/libexec/verus/z3"
          done
          runHook postInstall
        '';
        nativeBuildInputs = [
          pkgs.darwin.autoSignDarwinBinariesHook
          pkgs.darwin.cctools
          pkgs.makeWrapper
        ];
        pname = "verus";
        src = pkgs.fetchzip {
          hash = "sha256-SfsUx9m3n1+uHa7W97Auz+x3gSZkqirpmLOf9/YXbsw=";
          url = "https://github.com/verus-lang/verus/releases/download/release/${verusVersion}/verus-${verusVersion}-arm64-macos.zip";
        };
        version = verusVersion;
      };

      verusfmtVersion = "0.7.5";
      verusfmt = mkPrebuilt {
        installPhase = ''
          runHook preInstall
          install -Dm755 "$src/verusfmt" "$out/bin/verusfmt"
          wrapProgram "$out/bin/verusfmt" --prefix PATH : "${rustBinPath}"
          runHook postInstall
        '';
        nativeBuildInputs = [ pkgs.makeWrapper ];
        pname = "verusfmt";
        src = pkgs.fetchzip {
          hash = "sha256-gWL0S3VtceE4OSobu7pWh7dK1DBt6K20funres3hc8o=";
          url = "https://github.com/verus-lang/verusfmt/releases/download/v${verusfmtVersion}/verusfmt-aarch64-apple-darwin.tar.xz";
        };
        version = verusfmtVersion;
      };
    in
    {
      _module.args = { inherit verus verusfmt; };
    };
}
