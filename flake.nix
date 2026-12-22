{
  description = "TizenForge Add-ons: optional features for your TV, one package for each";

  inputs = {
    loader.url = "git+https://github.com/TizenForge/loader.git";
    platform = {
      url = "git+https://github.com/TizenForge/platform.git";
      inputs.loader.follows = "loader";
    };
  };

  outputs =
    {
      self,
      loader,
      platform,
    }:
    let
      pkgs = loader.inputs.nixpkgs.legacyPackages.x86_64-linux;
      inherit (pkgs) lib;
      # The build script of the HDMI crate compiles a kernel module for the TV with this compiler.
      clang = "${pkgs.llvmPackages.clang-unwrapped}/bin/clang";
      # Each add-on is one service in the crate tizenforge-<id> and the package <prefix>.addons.<id>.
      addOn =
        { id, ... }@options:
        { prefix }:
        loader.lib.nativeApp (
          {
            workspace = ./.;
            package = "tizenforge-${id}";
            inherit platform prefix;
            repository = "https://github.com/TizenForge/addons";
            service = true;
            onBoot = true;
            autoRestart = true;
            # Without this key, AMD shows a network error for a launch while the TV has no network.
            metadata."http://samsung.com/tv/metadata/use.network" = "false";
          }
          // options
          // {
            id = "addons.${id}";
          }
        );
      addOns = {
        hdmi = addOn {
          id = "hdmi";
          name = "HDMI Passthrough";
          # Only root can load a kernel module.
          context = "root";
          env.TF_CLANG = clang;
          licenses."vetro-audio-bridge-LICENSE.txt" = ./crates/tizenforge-hdmi/LICENSE-vetro-audio-bridge;
        };
        usb-ethernet = addOn {
          id = "usb-ethernet";
          name = "USB Ethernet";
          # Only root can rename a network interface.
          context = "root";
          licenses."vetro-plugins-LICENSE.txt" = ./crates/tizenforge-usb-ethernet/LICENSE-vetro-plugins;
        };
      };
      packages = lib.mapAttrs (_: package: package { prefix = "io.github.tizenforge"; }) addOns;
      # The output `name` of the add-on `id` is `id-name`.
      each = select: lib.concatMapAttrs (id: package: lib.mapAttrs' (name: lib.nameValuePair "${id}-${name}") (select package)) packages;
    in
    {
      lib = addOns;
      packages.x86_64-linux = packages // each (package: { inherit (package) debug; });
      checks.x86_64-linux = each (package: package.checks);
      apps.x86_64-linux = each (package: package.apps);
      devShells.x86_64-linux.default = loader.devShells.x86_64-linux.default.overrideAttrs { TF_CLANG = clang; };
      formatter.x86_64-linux = loader.formatter.x86_64-linux;
    };
}
