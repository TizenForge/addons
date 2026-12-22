<img src="icon.svg" alt="" width="96" height="96">

# TizenForge Add-ons

> Most of the code and the documentation in this repository were written with AI tools.

Add-ons are optional features for Samsung Tizen TVs with TizenForge. Each add-on is its own package, so you install only the features that you use. The two add-ons here are ports of the work of other developers.

| Add-on | What it does | Rights | Based on | State |
| --- | --- | --- | --- | --- |
| [HDMI Passthrough](docs/hdmi.md) (`hdmi`) | Sends the sound of an HDMI input to an eARC receiver without a decode on the TV, also DTS | root, loads a kernel module | [vetro-audio-bridge](https://github.com/swiezaczek/vetro-audio-bridge) by swiezaczek | Not tested with a receiver |
| [USB Ethernet](docs/usb-ethernet.md) (`usb-ethernet`) | Makes a USB Ethernet adapter the wired connection of the TV | root, restarts the network services | [vetro-plugins](https://github.com/andrearicci93/vetro-plugins) by andrearicci93 | Not tested with an adapter |

An add-on is on after its installation. To turn it off, open the TizenForge app on the TV and use its switch on the Startup page. The add-on then gives the TV its usual state back.

## Install

The add-ons need [TizenForge System](https://github.com/TizenForge/system), which starts them with the TV. `tizenforge setup --with hdmi` and `tizenforge setup --with usb-ethernet` install an add-on. To build one yourself:

```sh
nix build .#hdmi
tizenforge install --root --autostart result/io.github.tizenforge.addons.hdmi.tpk
```

An add-on also gives the usual state back when you uninstall it. A restart of the TV does the same.

## Make an add-on

An add-on is a normal Tizen package with a service that starts at boot. It can be in its own repository and does not need a change in TizenForge. [Make an add-on](docs/make-an-add-on.md) shows the steps and the rules. To add your add-on to the table above, open a pull request with a link to your repository.

## Development

[AGENTS.md](AGENTS.md) has the layout and the checks. A site can use `addons.lib.hdmi { prefix = "org.example"; }` in its flake to build an add-on with another prefix.

## License

Copyright (C) 2026 TizenForge contributors.

This program is released under the [GNU General Public License v3.0](LICENSE) (GPL-3.0-only).

HDMI Passthrough follows the method of [vetro-audio-bridge](https://github.com/swiezaczek/vetro-audio-bridge/) under the MIT license, see [LICENSE-vetro-audio-bridge](crates/tizenforge-hdmi/LICENSE-vetro-audio-bridge). USB Ethernet adapts the plugin `usb-ethernet` of [vetro-plugins](https://github.com/andrearicci93/vetro-plugins) under the MIT license, see [LICENSE-vetro-plugins](crates/tizenforge-usb-ethernet/LICENSE-vetro-plugins).

TizenForge is an independent project. Samsung, Google and The Linux Foundation do not make, approve or support it. Samsung is a trademark of Samsung Electronics Co., Ltd. Tizen is a trademark of The Linux Foundation. Android and Google Play are trademarks of Google LLC. Other names are trademarks of their owners.
