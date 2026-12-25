{
  perSystem =
    {
      lib,
      pkgs,
      rustToolchain,
      system,
      ...
    }:
    let
      verusVersion = "0.2026.12.20.7c69201";
      verusSources = {
        aarch64-darwin = {
          arch = "arm64-macos";
          hash = "sha256-K00XNpyOjhnSBFXNqKwFdoXA8HNUg+qWT5n0x7pWYnw=";
        };
        x86_64-linux = {
          arch = "x86-linux";
          hash = "sha256-6trvF5I0Pnu4wiDWNBHSKNiYCF9aZrynnhV1TPRDs2U=";
        };
      };
      verusSrcMeta = verusSources.${system};

      verus = pkgs.stdenvNoCC.mkDerivation {
        buildInputs = lib.optionals pkgs.stdenv.hostPlatform.isLinux [
          pkgs.stdenv.cc.cc.lib
          rustToolchain
        ];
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
          ${lib.optionalString pkgs.stdenv.hostPlatform.isDarwin ''
            install_name_tool -add_rpath "${rustToolchain}/lib" "$out/libexec/verus/rust_verify"
          ''}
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
          pkgs.makeWrapper
          pkgs.unzip
        ]
        ++ lib.optionals pkgs.stdenv.hostPlatform.isLinux [ pkgs.autoPatchelfHook ]
        ++ lib.optionals pkgs.stdenv.hostPlatform.isDarwin [
          pkgs.darwin.autoSignDarwinBinariesHook
          pkgs.darwin.cctools
        ];
        pname = "verus";
        src = pkgs.fetchurl {
          inherit (verusSrcMeta) hash;
          url = "https://github.com/verus-lang/verus/releases/download/release/${verusVersion}/verus-${verusVersion}-${verusSrcMeta.arch}.zip";
        };
        version = verusVersion;
      };

      verusfmtVersion = "0.7.5";
      verusfmtSources = {
        aarch64-darwin = {
          hash = "sha256-NcSNagE91xh7ddDZstdAFLjZqM7XqP9+7JOFbGIbsfQ=";
          target = "aarch64-apple-darwin";
        };
        x86_64-linux = {
          hash = "sha256-QfCTkE8OwErketwreujDmVJpQtd0Qar1OZ96x33gj8E=";
          target = "x86_64-unknown-linux-gnu";
        };
      };
      verusfmtSrcMeta = verusfmtSources.${system};

      verusfmt = pkgs.stdenvNoCC.mkDerivation {
        buildInputs = lib.optionals pkgs.stdenv.hostPlatform.isLinux [ pkgs.stdenv.cc.cc.lib ];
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
        nativeBuildInputs = [
          pkgs.makeWrapper
        ]
        ++ lib.optionals pkgs.stdenv.hostPlatform.isLinux [ pkgs.autoPatchelfHook ];
        pname = "verusfmt";
        src = pkgs.fetchurl {
          inherit (verusfmtSrcMeta) hash;
          url = "https://github.com/verus-lang/verusfmt/releases/download/v${verusfmtVersion}/verusfmt-${verusfmtSrcMeta.target}.tar.xz";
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
