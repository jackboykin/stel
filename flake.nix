{
  description = "the external tools stel's tests and offline checks call, at pinned versions";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/c40f3fa4eb374e1d5ee89ffe8a72ba531397d257";

  outputs =
    { nixpkgs, ... }:
    let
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
            LLVM-${version}-Linux-X64/bin/llvm-objcopy \
            LLVM-${version}-Linux-X64/bin/llvm-objdump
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
    in
    {
      devShells.${system}.default = pkgs.mkShellNoCC {
        packages = [
          llvm
          pkgs.glslang
          pkgs.shaderc
        ];
        # vk/check, the differential harness and the zink probe load this loader by path.
        VULKAN_LOADER = "${pkgs.vulkan-loader}/lib/libvulkan.so.1";
        LIBGLVND = "${pkgs.libglvnd}";
        LIBGLVND_DEV = "${pkgs.libglvnd.dev}";
        GFXRECONSTRUCT = "${pkgs.gfxreconstruct}";
      };

      packages.${system}.guest = pkgs.runCommand "stel-guest-tools" { } ''
        mkdir -p $out/bin $out/lib $out/share
        ln -s ${pkgs.qemu_kvm}/bin/qemu-system-x86_64 ${pkgs.pkgsStatic.busybox}/bin/busybox $out/bin
        ln -s ${wl-fill}/bin/wl-fill $out/bin
        ln -s ${pkgs.vulkan-loader}/lib/libvulkan.so.1 $out/lib/libvulkan.so.1
        ln -s ${pkgs.OVMF.fd}/FV/OVMF_CODE.fd ${pkgs.OVMF.fd}/FV/OVMF_VARS.fd $out/share
      '';
    };
}
