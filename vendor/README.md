# Changed copies of libraries

`Cargo.toml` uses these in place of the released ones (`[patch.crates-io]`).

## egui-wgpu 0.38.0

From crates.io (egui commit `21a8dcf`), MIT or Apache-2.0, licences beside it.

Why, two changes:

- The library draws every window anew in every frame, also when its picture is the same as
  before. With the level meters moving, an open EQ or device window cost most of the app's
  graphics load that way. Our change: `src/shown.rs`, its `mod shown` in `src/lib.rs` and the
  places in `src/winit.rs` that use it.
- Without a graphics card wgpu gets only Windows' software driver, about half a second per frame
  for the desk with moving meters. Our change: the `software` places in `src/winit.rs` and the
  dependency on `crates/software-render` in `Cargo.toml`, which then draws on the processor.

When updating egui:

1. Put the new release's `Cargo.toml`, `README.md` and `src` here as they are, and commit that
   alone, so the next commit shows only our change.
2. Bring both changes over (each place is marked "Not part of egui").
3. Check whether egui does it itself by now; then delete the copy and the `[patch.crates-io]`
   entry.

`cargo audit` does not check these copies, as they come from no registry: look for advisories
on egui-wgpu by hand.
