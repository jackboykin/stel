# The kernel module, built against a Rust-enabled kernel.
#
#   nix build --impure --expr 'let p = <nixpkgs>; in p.callPackage ./hosts/linux {kernel = <a Rust-enabled linux from p>;}'
#
# For iterating, `nix develop` on the same expression, then from the
# repository root: make $makeFlags M=$PWD/hosts/linux modules
{
  lib,
  stdenv,
  kernel,
  python3,
}:
stdenv.mkDerivation {
  pname = "stel";
  version = "0";
  src = lib.fileset.toSource {
    root = ../..;
    fileset = lib.fileset.unions [
      ../../core/src
      ../../scripts/check-stack.py
      (lib.fileset.fileFilter (f: f.hasExt "rs" || f.hasExt "c" || f.hasExt "h" || f.name == "Kbuild") ./.)
    ];
  };
  nativeBuildInputs = kernel.moduleBuildDependencies ++ [python3];
  makeFlags =
    kernel.commonMakeFlags
    ++ [
      "-C"
      "${kernel.dev}/lib/modules/${kernel.modDirVersion}/build"
    ];
  preBuild = ''
    makeFlagsArray+=("M=$PWD/hosts/linux" "INSTALL_MOD_PATH=$out")
  '';
  buildFlags = ["modules"];
  postBuild = ''
    python3 scripts/check-stack.py 1024 hosts/linux/host.o hosts/linux/glue.o
  '';
  installTargets = ["modules_install"];
}
