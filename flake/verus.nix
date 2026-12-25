{
  perSystem =
    {
      lib,
      pkgs,
      rustToolchain,
      ...
    }:
    let
      verusVersion = "0.2026.12.20.7c69201";
      verus = pkgs.stdenvNoCC.mkDerivation {
        dontBuild = true;
        dontConfigure = true;
        dontStrip = true;
        installPhase = ''
          runHook preInstall
          mkdir -p "$out/libexec/verus" "$out/bin"
          cp -r ./* "$out/libexec/verus/"
          chmod +x \
            "$out/libexec/verus/verus" \
            "$out/libexec/verus/cargo-verus" \
            "$out/libexec/verus/rust_verify" \
            "$out/libexec/verus/z3"
          install_name_tool -add_rpath "${rustToolchain}/lib" "$out/libexec/verus/rust_verify"
          for bin in verus cargo-verus; do
            makeWrapper "$out/libexec/verus/$bin" "$out/bin/$bin" \
              --prefix PATH : "${lib.makeBinPath [ rustToolchain ]}:$out/libexec/verus" \
              --set VERUS_USE_RUSTUP 0 \
              --set VERUS_Z3_PATH "$out/libexec/verus/z3"
          done
          runHook postInstall
        '';
        meta = {
          mainProgram = "verus";
          platforms = [ "aarch64-darwin" ];
        };
        nativeBuildInputs = [
          pkgs.darwin.autoSignDarwinBinariesHook
          pkgs.darwin.cctools
          pkgs.makeWrapper
          pkgs.unzip
        ];
        pname = "verus";
        src = pkgs.fetchurl {
          hash = "sha256-K00XNpyOjhnSBFXNqKwFdoXA8HNUg+qWT5n0x7pWYnw=";
          url = "https://github.com/verus-lang/verus/releases/download/release/${verusVersion}/verus-${verusVersion}-arm64-macos.zip";
        };
        version = verusVersion;
      };

      verusfmtVersion = "0.7.5";
      verusfmt = pkgs.stdenvNoCC.mkDerivation {
        dontBuild = true;
        dontConfigure = true;
        dontStrip = true;
        installPhase = ''
          runHook preInstall
          install -Dm755 verusfmt "$out/libexec/verusfmt/verusfmt"
          mkdir -p "$out/bin"
          makeWrapper "$out/libexec/verusfmt/verusfmt" "$out/bin/verusfmt" \
            --prefix PATH : "${lib.makeBinPath [ rustToolchain ]}"
          runHook postInstall
        '';
        meta = {
          mainProgram = "verusfmt";
          platforms = [ "aarch64-darwin" ];
        };
        nativeBuildInputs = [ pkgs.makeWrapper ];
        pname = "verusfmt";
        src = pkgs.fetchurl {
          hash = "sha256-NcSNagE91xh7ddDZstdAFLjZqM7XqP9+7JOFbGIbsfQ=";
          url = "https://github.com/verus-lang/verusfmt/releases/download/v${verusfmtVersion}/verusfmt-aarch64-apple-darwin.tar.xz";
        };
        version = verusfmtVersion;
      };
    in
    {
      _module.args = { inherit verus verusfmt; };
    };
}
