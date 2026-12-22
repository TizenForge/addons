# HDMI Passthrough

The add-on sends the sound of an HDMI input to an eARC receiver without a decode on the TV. Thus formats that the TV cannot decode, for example DTS, DTS-HD Master Audio and DTS:X, can reach the receiver. It follows the method of [vetro-audio-bridge](https://github.com/swiezaczek/vetro-audio-bridge) by swiezaczek.

No test had an eARC receiver yet. The checks on the TV showed only that the driver accepts each change.

## When it works

The service reads the state of the TV each second while the sound goes to a receiver. With another sound output it waits for an event of the TV.

- The TV sends its sound over eARC for 1.5 seconds: the service adds the three DTS formats to the EDID of the HDMI inputs. The EDID tells a player which formats it can send. The picture of an HDMI input then goes black for about one second.
- An HDMI input also plays its sound for 1.5 seconds: the service turns the loopback of the HDMI driver on. The loopback sends the sound of the input directly to eARC.
- The input stops, for example because an app plays: the service turns the loopback off after 1.5 seconds.
- eARC stops while the receiver is still the sound output: the service waits 8 seconds and then changes both back. A new video mode of a player can stop eARC for some seconds.
- The user selects another sound output: the service changes both back at once, because the TV speakers cannot play DTS.
- The TV goes into standby: the service clears the loopback in the memory of the driver only. After the wake-up it waits 10 seconds.

When eARC stops two times within 60 seconds after a change of the formats, the service does not change the formats again until it restarts. After an error it waits 5 seconds, and longer after each more error.

When the service ends, it changes both back. In standby it cannot change the EDID, so a restart of the TV does this.

## The kernel module

The stock driver `sdp_hdmi.ko` has the loopback, but nothing in the TV can turn it on. The function `tztv_hdmi_stc_earc_arc_loopback_ctrl` and its state are inside the driver. The service reaches them with a one-shot kernel module, which `build.rs` compiles from [hdmi_loopback.c](../crates/tizenforge-hdmi/kmod/hdmi_loopback.c) with clang. `TF_CLANG` names another clang.

The module init finds the driver context, takes the semaphore of the driver, sets the loopback flag, calls the enable function of the driver and releases the semaphore. The init returns `-ENOENT`, so the kernel frees the module at once. There are four modules:

| Module | Effect |
| --- | --- |
| `probe` | Checks the driver and writes its state to the kernel log. It changes nothing. |
| `enable` | Turns the loopback on |
| `disable` | Turns the loopback off |
| `forget` | Clears only the flag, without the registers, for standby |

`finit_module` needs the capability `CAP_SYS_MODULE`, so the service runs as root. The kernel of the S90C does not check signatures of modules. The service takes the `vermagic` text and the module template from the `sdp_hdmi.ko` of the TV. This repository has no bytes of the Samsung driver.

## Supported TVs

The offsets in the module are only correct for known driver code. The service compares the SHA-256 of the section `.text` of `sdp_hdmi.ko` with the list `DRIVERS` in [loopback.rs](../crates/tizenforge-hdmi/src/loopback.rs). With another driver it does nothing and writes the hash to its log. The list has one entry, the Samsung S90C with Tizen 7 and kernel 5.4.77.

A firmware update can change the driver. Then compare the offsets with the new driver code first, and add the hash only when they are the same. A TV with a One Connect box is not supported.

## Tests

The unit tests check the decisions of the service and the changes of the module file. On the S90C on 2026-12-21, the enable module set the loopback flag to 1, the disable module set it to 0, and the probe confirmed each change.

To see the state, read the log of the service and `dmesg | grep tf_hdmi`.
