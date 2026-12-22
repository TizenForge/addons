# USB Ethernet

The TV has drivers for USB adapters with a Realtek RTL8152 or RTL8153 chip (`r8152`) or an ASIX chip (`asix`, `ax88179_178a`). But the adapter gets the name `eth1`. connman has this name in its list of cellular interfaces, and the network services of Samsung use only `eth0`. So the TV does not use the adapter.

The add-on gives the name `eth0` to the adapter, and the built-in port then has the name `ethb`. It adapts the plugin `usb-ethernet` of [vetro-plugins](https://github.com/andrearicci93/vetro-plugins) by andrearicci93.

No test had a real adapter yet.

## When it works

The service reads the network interfaces in `/sys` every 2 seconds. It changes the names only when the adapter has a cable and the built-in port has none. A cable in the built-in port wins.

After a change of the names, the service restarts `connman`, `vd-net-config` and `net-config`. **The network of the TV, also WiFi, then stops for some seconds.** An SSH session can end.

The service gives the name back to the built-in port, with the same restart, in these cases:

- The adapter is disconnected.
- The service ends, for example because you turn the add-on off.
- The adapter has a cable, but it gets no IPv4 address in 60 seconds. The service writes the index of the interface to `/run/tizenforge-usb-ethernet.failed` and does not try the adapter again until it is disconnected.

A restart of the TV also gives the usual names back.

The service tries each change after 4 seconds and one more time after 20 seconds. It does not use adapters with the drivers `cdc_ether` and `cdc_ncm`, because phones use them too.

The network restart takes more than 8 seconds, and the TV gives a service 5 seconds at its end. So `systemd-run` does the restart outside the service.

## Tests

The unit tests use a copy of the folder structure of `/sys`.
