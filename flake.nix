{
  description = "the toolchain and external tools stel builds, tests and checks itself with, at pinned versions";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/4365aeb21ac258ef204a20bb47ad3c797ffdca85";

  outputs = {nixpkgs, ...}: let
    system = "x86_64-linux";
    pkgs = nixpkgs.legacyPackages.${system};

    # llvm's own release build: the assembler and disassembler the encoder and the
    # simulator's decoder are judged against must know gfx1201 as upstream ships it.
    llvm = pkgs.stdenvNoCC.mkDerivation rec {
      pname = "llvm";
      version = "23.1.6";
      src = pkgs.fetchurl {
        url = "https://github.com/llvm/llvm-project/releases/download/llvmorg-${version}/LLVM-${version}-Linux-X64.tar.zst";
        hash = "sha256-WeFCNPFFkn+YK1Bifouvry/KUBUbfZc9agtAeW3c/po=";
      };
      nativeBuildInputs = [
        pkgs.autoPatchelfHook
        pkgs.zstd
      ];
      buildInputs = [
        pkgs.stdenv.cc.cc.lib
        pkgs.zlib
      ];
      unpackPhase = ''
        zstd -dc --long=31 $src | tar x \
          LLVM-${version}-Linux-X64/bin/clang \
          LLVM-${version}-Linux-X64/bin/clang-23 \
          LLVM-${version}-Linux-X64/bin/llvm-nm \
          LLVM-${version}-Linux-X64/bin/llvm-objcopy \
          LLVM-${version}-Linux-X64/bin/llvm-objdump \
          LLVM-${version}-Linux-X64/bin/llvm-readelf \
          LLVM-${version}-Linux-X64/bin/llvm-readobj
      '';
      dontConfigure = true;
      dontBuild = true;
      dontStrip = true;
      installPhase = ''
        mkdir $out
        cp -a LLVM-${version}-Linux-X64/bin $out
      '';
    };

    pinned = file: let
      pin = builtins.fromTOML (builtins.readFile file);
    in
      if pin ? url
      then
        pkgs.fetchurl ({inherit (pin) url hash;}
          // pkgs.lib.optionalAttrs (pin ? name) {inherit (pin) name;})
      else
        pkgs.fetchgit {
          url = pin.repo;
          rev = pin.commit;
          sparseCheckout = pin.sparse or [];
          inherit (pin) hash;
        };

    # A suite published one file at a time: every file of its pin, in one
    # directory, by one fetch. Each file is held to its own hash and the
    # directory to the pin's, and a transfer that stands still is given up
    # and tried again.
    vectors = file: let
      pin = builtins.fromTOML (builtins.readFile file);
    in
      pkgs.runCommand "vectors" {
        nativeBuildInputs = [pkgs.curl pkgs.openssl];
        SSL_CERT_FILE = "${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt";
        outputHashMode = "recursive";
        outputHash = pin.hash;
        files = pkgs.lib.concatStrings (pkgs.lib.mapAttrsToList (name: hash: "${name} ${hash}\n") pin.files);
        passAsFile = ["files"];
      } ''
        mkdir $out
        while read -r name hash; do
          printf 'url = "%s"\noutput = "%s"\n' "${pin.base}$name" "$out/$name"
        done < $filesPath > fetch
        curl --config fetch --fail --location --create-dirs --parallel --parallel-max 16 \
          --retry 5 --retry-all-errors --speed-limit 1024 --speed-time 20
        while read -r name hash; do
          [ "sha256-$(openssl dgst -sha256 -binary "$out/$name" | base64)" = "$hash" ] || {
            echo "$name is not the file its hash names" >&2
            exit 1
          }
        done < $filesPath
      '';

    # The streams the conformance suite's video decode cases read, laid out
    # as the suite names them: it opens them from where it is started, not
    # from its archive.
    ctsData = pkgs.runCommand "vulkan-cts-data" {} ''
      mkdir -p $out/vulkan
      ln -s ${vectors ./tools/cts/video-samples.toml} $out/vulkan/video
    '';

    # The suite's OpenGL ES 2 and 3 modules, which nixpkgs builds no part of,
    # and in `cases` the ones a conforming driver passes.
    glesCts = pkgs.vulkan-cts.overrideAttrs (old: {
      pname = "gles-cts";
      cmakeFlags = old.cmakeFlags ++ ["-DDEQP_TARGET=surfaceless"];
      ninjaFlags = ["deqp-gles2" "deqp-gles3"];
      installPhase = ''
        mkdir -p $out/bin $out/data $out/cases
        for module in gles2 gles3; do
          cp modules/$module/deqp-$module $out/bin
          cp -r modules/$module/$module $out/data
          sort -u ../android/cts/main/$module-main-*.txt > $out/cases/$module.txt
        done
      '';
      postFixup = ''
        for module in $out/bin/*; do
          wrapProgram $module --set EGL_PLATFORM surfaceless \
            --add-flags "--deqp-archive-dir=$out/data --deqp-surface-type=pbuffer" \
            --add-flags "--deqp-surface-width=256 --deqp-surface-height=256" \
            --add-flags "--deqp-gl-config-name=rgba8888d24s8ms0"
        done
      '';
    });

    h264Pin = builtins.fromTOML (builtins.readFile ./codec/judge/h264-vectors.toml);
    h264Vectors = keep: let
      member = archive: name: "unzip -p ${archive} ${pkgs.lib.escapeShellArg name}";
      unpack = name: stream: let
        archive = pkgs.fetchurl {
          url = h264Pin.base + stream.archive;
          inherit (stream) hash;
        };
      in
        if stream ? stream
        then
          ''
            ${member archive stream.stream} > $out/${name}.h264
          ''
          + pkgs.lib.optionalString (stream ? pictures) ''
            ${member archive stream.pictures} ${pkgs.lib.optionalString (stream ? head) "| head -c ${toString stream.head}"} > $out/${name}.yuv
          ''
        else ''
          ln -s ${archive} $out/${name}.h264
        '';
      streams = pkgs.lib.filterAttrs (name: stream: keep name) h264Pin.streams;
    in
      pkgs.runCommand "h264-vectors" {nativeBuildInputs = [pkgs.unzip];}
      ("mkdir $out\n" + pkgs.lib.concatStrings (pkgs.lib.mapAttrsToList unpack streams));

    # nixpkgs builds its kernel with Rust but without the firmware loader's abstractions.
    kernel = pkgs.linux_7_4.override {
      structuredExtraConfig.RUST_FW_LOADER_ABSTRACTIONS = pkgs.lib.kernel.yes;
    };
  in {
    devShells.${system}.default = pkgs.mkShell {
      packages = [
        llvm
        pkgs.glslang
        pkgs.shaderc
        pkgs.cargo
        pkgs.rustc
        pkgs.clippy
        # The import and doc-comment options in rustfmt.toml are still unstable ones.
        (pkgs.rustfmt.override {asNightly = true;})
        pkgs.ast-grep
        pkgs.cargo-mutants
        pkgs.python3
        pkgs.ruff
        pkgs.shfmt
        pkgs.alejandra
        # pdftotext, which turns a pinned specification to the text an extractor reads.
        pkgs.poppler-utils
        pkgs.clang-tools
        # lake, at the Lean toolchain proofs/lean-toolchain names.
        pkgs.elan
      ];
      # scripts/shell.sh enters this shell unless it is already inside it.
      STEL_SHELL = "1";
      # The gate type-checks for arm64 against a standard library cargo builds from this.
      RUST_LIB_SRC = "${pkgs.rustPlatform.rustLibSrc}";
      VULKAN_LOADER = "${pkgs.vulkan-loader}/lib/libvulkan.so.1";
      GFXRECONSTRUCT = "${pkgs.gfxreconstruct}";
      STEL_LINUX = "${pinned ./tools/extract-regs/pin.toml}";
      STEL_MESA = "${pinned ./tools/extract-mesa/pin.toml}";
      STEL_VULKAN_HEADERS = "${pinned ./tools/extract-vk/pin.toml}";
      STEL_SPIRV_HEADERS = "${pinned ./tools/extract-spirv/pin.toml}";
      STEL_GL_REGISTRY = "${pinned ./tools/extract-gl/pin.toml}";
      STEL_EGL_REGISTRY = "${pinned ./tools/extract-egl/pin.toml}";
      STEL_AMD_ISA = "${pinned ./tools/extract-isa/pin.toml}";
      STEL_LLAMA = "${pinned ./diff/llama/pin.toml}";
      STEL_VULKAN_CTS = "${pkgs.vulkan-cts}";
      STEL_VULKAN_CTS_DATA = "${ctsData}";
      STEL_GLES_CTS = "${glesCts}";
      # What the codec crate is written from, and what its judge decodes.
      STEL_AV1_SPEC = "${pinned ./codec/av1-spec.toml}";
      STEL_AV1_VECTORS = "${vectors ./codec/judge/av1-vectors.toml}";
      STEL_H264_SPEC = "${pinned ./codec/h264-spec.toml}";
      STEL_H264_VECTORS = "${h264Vectors (name: builtins.elem name h264Pin.gate)}";
    };

    packages.${system} = {
      module = pkgs.callPackage ./hosts/linux {
        inherit kernel;
        strict = true;
      };

      # The Argon streams, which the gate script's `argon` step judges the codec crate by.
      av1-argon = pkgs.runCommand "av1-argon" {nativeBuildInputs = [pkgs.zstd];} ''
        mkdir $out
        tar -xf ${pinned ./codec/judge/av1-argon.toml} -C $out --strip-components=1
      '';

      h264-vectors = h264Vectors (name: true);
      av1-vectors = vectors ./codec/judge/av1-vectors.toml;
    };
  };
}
