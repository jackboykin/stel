# A NixOS module: a desktop session on the card stel holds. The card gets a
# name kwin can be given, /dev/dri/stel (kwin splits its list of devices at
# colons, which a by-path name has), and every program draws through zink on
# stel's Vulkan driver, which the system is told of, not the session's
# environment. Loading stel.ko for the card, and before any other driver
# that would take it, is the system's own to arrange.
{
  config,
  lib,
  pkgs,
  ...
}: let
  cfg = config.hardware.stel-session;
  # What a compositor needs of the driver is not all proven yet.
  driver = pkgs.callPackage ../drm {unproven = true;};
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

    hardware.graphics.extraPackages = [driver];

    # Mesa has no driver named for stel's kernel one.
    environment.etc."drirc".text = ''
      <driconf>
        <device driver="loader" kernel_driver="stel">
          <application name="Default">
            <option name="dri_driver" value="zink"/>
          </application>
        </device>
      </driconf>
    '';

    environment.sessionVariables.KWIN_DRM_DEVICES = "/dev/dri/stel";
  };
}
