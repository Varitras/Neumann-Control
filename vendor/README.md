# Changed copies of libraries

`Cargo.toml` uses these in place of the released ones (`[patch.crates-io]`).

## egui-wgpu 0.38.0

From crates.io (egui commit `21a8dcf`), MIT or Apache-2.0, licences beside it.

Why: the library draws every window anew in every frame, also when its picture is the same as
before. With the level meters moving, an open EQ or device window cost most of the app's graphics
load that way.

When updating egui:

1. Put the new release's `Cargo.toml`, `README.md` and `src` here as they are, and commit that
   alone, so the next commit shows only our change.
2. Bring our change over: `src/shown.rs`, its `mod shown` in `src/lib.rs` and the places in
   `src/winit.rs` that use it.
3. Check whether egui does it itself by now; then delete the copy and the `[patch.crates-io]`
   entry.

`cargo audit` does not check these copies, as they come from no registry: look for advisories
on egui-wgpu by hand.
