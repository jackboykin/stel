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
  # A warning from either compiler fails the build. For a pinned kernel and
  # toolchain; another compiler's new warning should not stop a user.
  strict ? false,
}:
stdenv.mkDerivation {
  pname = "stel";
  version = "0";
  outputs = ["out" "obj"];
  src = lib.fileset.toSource {
    root = ../..;
    fileset = lib.fileset.unions [
      ../../core/src
      (lib.fileset.fileFilter (f: f.hasExt "rs" || f.hasExt "c" || f.hasExt "h" || f.name == "Kbuild") ./.)
    ];
  };
  nativeBuildInputs = kernel.moduleBuildDependencies;
  makeFlags =
    kernel.commonMakeFlags
    ++ [
      "-C"
      "${kernel.dev}/lib/modules/${kernel.modDirVersion}/build"
    ]
    ++ lib.optional strict "W=e";
  preBuild = ''
    makeFlagsArray+=("M=$PWD/hosts/linux" "INSTALL_MOD_PATH=$out")
  '';
  buildFlags = ["modules"];
  installTargets = ["modules_install"];
  # What the object checks read: the linked module, its Rust half, and the C half's frames.
  postInstall = ''
    install -Dm444 -t $obj hosts/linux/stel.o hosts/linux/host.o hosts/linux/glue.su
  '';
}
