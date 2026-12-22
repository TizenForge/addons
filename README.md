<img src="icon.svg" alt="" width="96" height="96">

# TizenForge Add-ons

These experimental services change audio or networking on a Samsung TV. Both need root and [TizenForge System](https://github.com/TizenForge/system). Neither has been tested with the intended external hardware.

| Add-on | Intended use | What changes |
| --- | --- | --- |
| [HDMI Passthrough](docs/hdmi.md) | Send HDMI audio, including DTS, unchanged to an eARC receiver. | Loads a kernel module. Only for the S90C with Tizen 7.0. |
| [USB Ethernet](docs/usb-ethernet.md) | Use a USB Ethernet adapter for the wired connection. | Restarts the network services. |

## Install

Use the [development CLI](https://github.com/TizenForge/tizenforge#getting-started) on Linux. Run `tizenforge check --root` before proceeding. Each command below runs **full setup**, which also installs Launcher and changes Home. Choose only the add-on you intend to test.

| Add-on | Install with full setup | Remove just the add-on |
| --- | --- | --- |
| HDMI Passthrough | `tizenforge setup --with hdmi` | `tizenforge uninstall io.github.tizenforge.addons.hdmi` |
| USB Ethernet | `tizenforge setup --with usb-ethernet` | `tizenforge uninstall io.github.tizenforge.addons.usb-ethernet` |

The service starts after installation. To switch it off and restore normal behavior, open **Startup** in the TizenForge app. Removing the add-on leaves the rest of the setup in place. You can also [undo full setup](https://github.com/TizenForge/tizenforge/blob/main/docs/setup.md#remove-tizenforge).

To build and install your own HDMI package on a TV with System, run these commands.

```sh
nix build .#hdmi
tizenforge install --root --autostart result/io.github.tizenforge.addons.hdmi.tpk
```

## Make an add-on

An add-on is a normal Tizen package with a service that starts at boot. It can be in its own repository and does not need a change in TizenForge. [Make an add-on](docs/make-an-add-on.md) shows the steps and the rules. To add your add-on to the table above, open a pull request with a link to your repository.

## Development

[AGENTS.md](AGENTS.md) has the layout and the checks. A site can use `addons.lib.hdmi { prefix = "org.example"; }` in its flake to build an add-on with another prefix.

> Most of the code and the documentation in this repository were written with AI tools.

## License

Copyright (C) 2026 TizenForge contributors.

This program is released under the [GNU General Public License v3.0](LICENSE) (GPL-3.0-only).

HDMI Passthrough follows the method of [vetro-audio-bridge](https://github.com/swiezaczek/vetro-audio-bridge/) under the MIT license, see [LICENSE-vetro-audio-bridge](crates/tizenforge-hdmi/LICENSE-vetro-audio-bridge). USB Ethernet adapts the plugin `usb-ethernet` of [vetro-plugins](https://github.com/andrearicci93/vetro-plugins) under the MIT license, see [LICENSE-vetro-plugins](crates/tizenforge-usb-ethernet/LICENSE-vetro-plugins).

TizenForge is an independent project. Samsung, Google and The Linux Foundation do not make, approve or support it. Samsung is a trademark of Samsung Electronics Co., Ltd. Tizen is a trademark of The Linux Foundation. Android and Google Play are trademarks of Google LLC. Other names are trademarks of their owners.
