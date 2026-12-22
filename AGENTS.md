addons has the optional features of TizenForge. Each folder in `crates` is one add-on: a service on the crates of `platform` that the `lib.nativeApp` function of `loader` packages. The table in [README.md](README.md) lists them, and `docs` has one page for each. The function `addOn` in `flake.nix` has the options that all add-ons share.

While you change code, use the dev shell of the flake. It builds for the TV, so host tests need the explicit target. Run `nix flake check` before a commit:

```sh
nix develop
cargo test --workspace --target x86_64-unknown-linux-gnu
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

- To add an add-on, follow [docs/make-an-add-on.md](docs/make-an-add-on.md).
- An add-on must give the TV its usual state back within 5 seconds after `Application::stopped` becomes true.
- An add-on must find the state that an earlier process left after a crash.
- Do not change the offsets in `crates/tizenforge-hdmi/kmod/hdmi_loopback.c` without a check of the driver code. A wrong offset writes to a wrong address in the kernel.
- Do not use the registers of the HDMI driver in standby. The access stops the TV.
- Never print the files in `/var/lib/connman/*/settings`. They have the WiFi passwords.
- Each `unsafe` block has a `// SAFETY:` comment.
