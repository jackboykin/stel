# The Vulkan driver over the kernel host's ioctls, and the file that names
# it to the Vulkan loader.
#
#   nix build --impure --expr '(import <nixpkgs> {}).callPackage ./hosts/drm {}'
{
  lib,
  rustPlatform,
  unproven ? false,
}:
rustPlatform.buildRustPackage {
  pname = "stel-drm";
  version = "0";
  # Cargo reads every member of the workspace to build one.
  src = lib.fileset.toSource {
    root = ../..;
    fileset = lib.fileset.difference ../.. (lib.fileset.maybeMissing ../../target);
  };
  cargoLock.lockFile = ../../Cargo.lock;
  cargoBuildFlags = ["--package" "stel-drm" "--lib"] ++ lib.optionals unproven ["--features" "unproven"];
  # The gate tests the workspace; this only builds the driver.
  doCheck = false;
  postInstall = ''
    mkdir -p $out/share/vulkan/icd.d
    cat > $out/share/vulkan/icd.d/stel_icd.x86_64.json << JSON
    {
        "file_format_version": "1.0.0",
        "ICD": {
            "library_path": "$out/lib/libstel_drm.so",
            "api_version": "1.1.0"
        }
    }
    JSON
  '';
}
