# A NixOS module: a desktop session on the card stel holds. The card gets a
# name kwin can be given, /dev/dri/stel (kwin splits its list of devices at
# colons, which a by-path name has), and every program of a session draws
# through zink on stel's Vulkan driver, the only one the loader is shown.
# Loading stel.ko for the card, and before any other driver that would take
# it, is the system's own to arrange.
{
  config,
  lib,
  pkgs,
  ...
}: let
  cfg = config.hardware.stel-session;
  driver = pkgs.callPackage ../drm {};
in {
  options.hardware.stel-session = {
    enable = lib.mkEnableOption "a desktop session on the card stel holds";
    address = lib.mkOption {
      type = lib.types.str;
      example = "0000:03:00.0";
      description = "The card's PCI address.";
    };
  };

  config = lib.mkIf cfg.enable {
    services.udev.extraRules = ''
      SUBSYSTEM=="drm", KERNEL=="card*", KERNELS=="${cfg.address}", SYMLINK+="dri/stel"
    '';

    environment.sessionVariables = {
      KWIN_DRM_DEVICES = "/dev/dri/stel";
      # Mesa has no driver named for stel's kernel one.
      MESA_LOADER_DRIVER_OVERRIDE = "zink";
      VK_DRIVER_FILES = "${driver}/share/vulkan/icd.d/stel_icd.x86_64.json";
      # What a compositor needs of the driver is not all proven yet.
      STEL_UNPROVEN = "1";
    };
  };
}
