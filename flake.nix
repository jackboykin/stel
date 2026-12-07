{
  description = "the toolchain and external tools stel builds, tests and checks itself with, at pinned versions";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/c40f3fa4eb374e1d5ee89ffe8a72ba531397d257";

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

    wl-fill = pkgs.stdenv.mkDerivation {
      name = "wl-fill";
      src = ./tools/wl-fill;
      nativeBuildInputs = [
        pkgs.pkg-config
        pkgs.wayland-scanner
      ];
      buildInputs = [
        pkgs.wayland
        pkgs.libglvnd
      ];
      buildPhase = ''
        x=${pkgs.wayland-protocols}/share/wayland-protocols/stable/xdg-shell/xdg-shell.xml
        wayland-scanner client-header $x xdg-shell-client-protocol.h
        wayland-scanner private-code $x xdg-shell-protocol.c
        $CC -O1 -Wall -Werror -o wl-fill fill.c xdg-shell-protocol.c \
          $(pkg-config --cflags --libs wayland-client wayland-egl egl glesv2)
      '';
      installPhase = "install -D wl-fill $out/bin/wl-fill";
    };

    # The guest's firmware, which has the card's own driver light a monitor
    # at its highest mode, as a board's firmware does. edk2's console asks
    # for 1280x800 otherwise, and takes 800x600 for the pipe to scale when
    # the driver has no such mode.
    ovmf = pkgs.OVMF.overrideAttrs (o: {
      postPatch =
        (o.postPatch or "")
        + ''
          substituteInPlace OvmfPkg/Include/Dsc/OvmfDisplayPcds.dsc.inc \
            --replace-fail "PcdVideoHorizontalResolution|1280" "PcdVideoHorizontalResolution|0" \
            --replace-fail "PcdVideoVerticalResolution|800" "PcdVideoVerticalResolution|0"
        '';
    });

    regs-read = pkgs.runCommandCC "regs-read" {} ''
      mkdir -p $out/bin
      $CC -O1 -Wall -Werror -o $out/bin/regs-read ${./tools/regs/read.c}
    '';

    dmabuf-decode =
      pkgs.runCommandCC "dmabuf-decode" {
        nativeBuildInputs = [pkgs.pkg-config];
        buildInputs = [pkgs.ffmpeg-headless pkgs.vulkan-headers pkgs.libdrm];
      } ''
        mkdir -p $out/bin
        $CC -O1 -Wall -Werror -o $out/bin/dmabuf-decode ${./tools/dmabuf-decode/decode.c} \
          $(pkg-config --cflags --libs libavformat libavcodec libavutil libdrm)
      '';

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

    # A suite published one file at a time: every file of its pin, in one directory.
    vectors = file: let
      pin = builtins.fromTOML (builtins.readFile file);
    in
      pkgs.linkFarm "vectors" (pkgs.lib.mapAttrsToList (name: hash: {
          inherit name;
          path = pkgs.fetchurl {
            url = pin.base + name;
            inherit hash;
          };
        })
        pin.files);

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
    kernel = pkgs.linux_7_3.override {
      structuredExtraConfig.RUST_FW_LOADER_ABSTRACTIONS = pkgs.lib.kernel.yes;
    };

    # The kernel scripts/guest.sh boots: x86's defconfig as a kvm guest with
    # scripts/guest-kernel.config over it, small enough to build in minutes.
    # clang builds it, since Kconfig allows Rust beside kasan under no other.
    guestKernel = let
      inherit (pkgs.llvmPackages) stdenv;
      inherit (pkgs.linux_7_3) src version;
      asked = ./scripts/guest-kernel.config;
      configfile = stdenv.mkDerivation {
        name = "stel-guest-kernel-config";
        inherit src;
        nativeBuildInputs = [pkgs.bison pkgs.flex pkgs.perl pkgs.rustc-unwrapped pkgs.rust-bindgen-unwrapped];
        RUST_LIB_SRC = pkgs.rustPlatform.rustLibSrc;
        makeFlags = guestKernel.commonMakeFlags;
        buildPhase = ''
          patchShebangs scripts
          make $makeFlags defconfig kvm_guest.config
          cat ${asked} >> .config
          make $makeFlags olddefconfig
          if grep '^CONFIG_' ${asked} | grep -Fvxf .config; then
            echo "scripts/guest-kernel.config: Kconfig dropped the lines above" >&2
            exit 1
          fi
        '';
        installPhase = "cp .config $out";
        dontFixup = true;
      };
    in
      pkgs.linuxManualConfig {
        inherit src version stdenv configfile;
        # What nixpkgs asks of a config it cannot read while evaluating.
        config = {
          CONFIG_MODULES = "y";
          CONFIG_FW_LOADER = "y";
          CONFIG_RUST = "y";
        };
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
        # The card is a model: a case run twice runs the same, so a group with
        # a failure is not run again to look for flakes. The runner's own tests
        # wait for a flake to be found, so they are not run.
        (pkgs.deqp-runner.overrideAttrs (o: {
          patches = (o.patches or []) ++ [./tools/cts/deqp-runner-once.patch];
          doCheck = false;
        }))
      ];
      # scripts/gate.sh enters this shell unless it is already inside it.
      STEL_SHELL = "1";
      # The gate type-checks for arm64 against a standard library cargo builds from this.
      RUST_LIB_SRC = "${pkgs.rustPlatform.rustLibSrc}";
      # vk/check, the differential harness and the zink probe load this loader by path.
      VULKAN_LOADER = "${pkgs.vulkan-loader}/lib/libvulkan.so.1";
      LIBGLVND = "${pkgs.libglvnd}";
      LIBGLVND_DEV = "${pkgs.libglvnd.dev}";
      GFXRECONSTRUCT = "${pkgs.gfxreconstruct}";
      # What the extractors, the zink probe and the differential corpus read.
      STEL_LINUX = "${pinned ./tools/extract-regs/pin.toml}";
      STEL_MESA = "${pinned ./tools/extract-mesa/pin.toml}";
      STEL_VULKAN_HEADERS = "${pinned ./tools/extract-vk/pin.toml}";
      STEL_SPIRV_HEADERS = "${pinned ./tools/extract-spirv/pin.toml}";
      STEL_AMD_ISA = "${pinned ./tools/extract-isa/pin.toml}";
      STEL_LLAMA = "${pinned ./diff/llama/pin.toml}";
      STEL_VULKAN_CTS = "${pkgs.vulkan-cts}";
      # What the codec crate is written from, and what its judge decodes.
      STEL_AV1_SPEC = "${pinned ./codec/av1-spec.toml}";
      STEL_AV1_VECTORS = "${vectors ./codec/judge/av1-vectors.toml}";
      STEL_H264_SPEC = "${pinned ./codec/h264-spec.toml}";
      STEL_H264_VECTORS = "${h264Vectors (name: builtins.elem name h264Pin.gate)}";
    };

    # The unit scripts/vfio-run.sh starts.
    nixosModules.vfio-lend = ./scripts/vfio-lend.nix;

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

      guest-kernel = guestKernel;
      guest-module = pkgs.callPackage ./hosts/linux {kernel = guestKernel;};

      # The system guest stages run on, laid out as nixos lays out
      # /run/current-system, whatever system the host booted.
      guest-system = let
        nixos = nixpkgs.lib.nixosSystem {
          inherit system;
          modules = [
            {
              boot.isContainer = true;
              services.desktopManager.plasma6.enable = true;
              hardware.graphics.enable = true;
              system.stateVersion = "26.11";
            }
          ];
        };
        c = nixos.config;
        drivers = pkgs.buildEnv {
          name = "graphics-drivers";
          paths = [c.hardware.graphics.package] ++ c.hardware.graphics.extraPackages;
        };
      in
        pkgs.runCommand "stel-guest-system" {} ''
          mkdir -p $out/firmware
          ln -s ${c.system.path} $out/sw
          ln -s ${c.system.build.etc}/etc $out/etc
          ln -s ${drivers} $out/opengl-driver
          ln -s ${pkgs.linux-firmware}/lib/firmware/amdgpu $out/firmware/amdgpu
        '';

      guest = pkgs.runCommand "stel-guest-tools" {} ''
        mkdir -p $out/bin $out/lib $out/share
        ln -s ${pkgs.qemu_kvm}/bin/qemu-system-x86_64 ${pkgs.pkgsStatic.busybox}/bin/busybox $out/bin
        ln -s ${wl-fill}/bin/wl-fill ${regs-read}/bin/regs-read ${dmabuf-decode}/bin/dmabuf-decode $out/bin
        ln -s ${pkgs.glmark2}/bin/glmark2-es2-wayland $out/bin
        ln -s ${pkgs.vulkan-loader}/lib/libvulkan.so.1 $out/lib/libvulkan.so.1
        ln -s ${ovmf.fd}/FV/OVMF_CODE.fd ${ovmf.fd}/FV/OVMF_VARS.fd $out/share
        ln -s ${pinned ./tools/extract-regs/pin.toml}/drivers/gpu/drm/amd/include/asic_reg/dcn/dcn_4_1_0_offset.h $out/share
      '';
    };
  };
}
