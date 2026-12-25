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
          makeWrapper "$out/libexec/verus/verus" "$out/bin/verus" \
            --prefix PATH : "${lib.makeBinPath [ rustToolchain ]}:$out/libexec/verus" \
            --set VERUS_USE_RUSTUP 0 \
            --set VERUS_Z3_PATH "$out/libexec/verus/z3"
          makeWrapper "$out/libexec/verus/cargo-verus" "$out/bin/cargo-verus" \
            --prefix PATH : "${lib.makeBinPath [ rustToolchain ]}:$out/libexec/verus" \
            --set VERUS_USE_RUSTUP 0 \
            --set VERUS_Z3_PATH "$out/libexec/verus/z3"
          runHook postInstall
        '';
        meta.mainProgram = "verus";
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
        dontStrip = true;
        installPhase = ''
          runHook preInstall
          install -Dm755 verusfmt "$out/libexec/verusfmt/verusfmt"
          mkdir -p "$out/bin"
          makeWrapper "$out/libexec/verusfmt/verusfmt" "$out/bin/verusfmt" \
            --prefix PATH : "${lib.makeBinPath [ rustToolchain ]}"
          runHook postInstall
        '';
        meta.mainProgram = "verusfmt";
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
      _module.args = {
        inherit
          # keep-sorted start
          verus
          verusfmt
          # keep-sorted end
          ;
      };
    };
}
