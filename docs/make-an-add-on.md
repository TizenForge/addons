# Make an add-on

An add-on is a Tizen package with one service that starts at boot. TizenForge has no plugin interface: Startup starts each installed service that has the `on-boot` flag, and the Startup page of the TizenForge app shows a switch for it. So your add-on can be in your own repository.

## In your own repository

Use `loader.lib.nativeApp` in your flake:

```nix
loader.lib.nativeApp {
  crate = ./.;
  inherit platform;
  prefix = "org.example";
  id = "my-add-on";
  name = "My Add-on";
  service = true;
  onBoot = true;
  autoRestart = true;
  context = "root";
}
```

- `name` is the text on the Startup page.
- Use `context = "root"` only when the feature needs root. The page then shows the mark "Root".
- `autoRestart` asks the TV to start the service again after a crash. But the S90C does not do this, and TizenForge System restarts only the services whose package ID starts with its own prefix, for example `io.github.tizenforge`.

The [packaging guide](https://github.com/TizenForge/loader/blob/main/docs/packaging.md) describes all options. The main function is a loop:

```rust
tizenforge_app::app_main!(main);

fn main(app: &Application) -> Result<(), Box<dyn std::error::Error>> {
    clean_up_after_a_crash();
    while !app.stopped() {
        work();
        app.wait(Duration::from_secs(2))?;
    }
    give_the_usual_state_back();
    Ok(())
}
```

## Rules

- The user can turn the add-on off at any time. The main function must then return within 5 seconds, and the TV must have its usual state again. The TV does this for an uninstall too. Only a service with `context = "root"` gets this time, because the TV kills a service in the owner context at once.
- Work that takes longer than 5 seconds must run outside the service, for example with `systemd-run`.
- A crash gives no time for a cleanup. Write a marker file in `/run` before a change, and look for it at the start. A restart of the TV empties `/run`.
- On a TV that the add-on does not support, write the reason to the log and do nothing. Do not end the service, because a service that ends starts again.
- Do not change files of the TV that stay after a restart.
- Tell the user in the documentation when the network or the picture stops for some seconds.

## In this repository

1. Add the crate `crates/tizenforge-<id>`.
2. Add the add-on to `addOns` in `flake.nix`. The checks and the release find it there.
3. Add a page in `docs` and a row to the table in `README.md`.
4. For `tizenforge setup`, add the package to `manifest.json` of the tizenforge repository.
