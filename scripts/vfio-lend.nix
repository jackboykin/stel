# The NixOS half of scripts/vfio-run.sh: the unit that lends a card, and leave
# for one user to start it. As root it runs vfio-lend.sh and card.sh, pinned
# here, to bind vfio-pci and to give the card back; the payload between is a
# file the user writes, run as that user.
{
  config,
  lib,
  pkgs,
  ...
}: let
  cfg = config.services.stel-vfio-lend;
  lend = verb: "+${pkgs.bash}/bin/bash ${./vfio-lend.sh} ${verb}";
in {
  options.services.stel-vfio-lend = {
    enable = lib.mkEnableOption "lending a card to vfio-pci for stel's scripts/vfio-run.sh";
    user = lib.mkOption {
      type = lib.types.str;
      description = "Who the card is lent to, and who starts the unit without a password.";
    };
    address = lib.mkOption {
      type = lib.types.str;
      example = "0000:03:00.0";
      description = "The card's PCI address.";
    };
  };

  config = lib.mkIf cfg.enable {
    systemd.services.stel-vfio-lend = {
      description = "the card at ${cfg.address}, lent to vfio-pci for one payload";
      path = [pkgs.kmod];
      environment = {
        PCI_ADDR = cfg.address;
        CARD = "${./card.sh}";
      };
      serviceConfig = {
        Type = "oneshot";
        User = cfg.user;
        ExecStartPre = lend "lend ${cfg.user}";
        ExecStart = pkgs.writeShellScript "stel-vfio-lend-payload" ''exec "/run/user/$UID/stel-vfio-lend/payload"'';
        ExecStopPost = lend "restore";
        # vfio pins the memory the payload maps for the card.
        LimitMEMLOCK = "infinity";
        # The payload bounds itself; this bounds one that does not.
        TimeoutStartSec = "30min";
      };
    };

    security.polkit.extraConfig = ''
      polkit.addRule(function(action, subject) {
        if (action.id == "org.freedesktop.systemd1.manage-units" &&
            action.lookup("unit") == "stel-vfio-lend.service" &&
            ["start", "stop"].indexOf(action.lookup("verb")) >= 0 &&
            subject.user == "${cfg.user}") {
          return polkit.Result.YES;
        }
      });
    '';
  };
}
