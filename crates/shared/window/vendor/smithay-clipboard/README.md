# smithay-clipboard 0.7.3

Vendored from [sunsided/smithay-clipboard](https://github.com/sunsided/smithay-clipboard/tree/f712b0c8d268b3e6b53ed544d62b65377c69db94) under the MIT license in LICENSE.
Only the manifest, library sources and license are included. The manifest
omits the extra SCTK development features used by the upstream examples.

GNOME delivers a drag to one data device. Both egui-winit and app-window
must resolve to this same package. The upstream fork only reports completed
drops. Local changes in src/drops.rs and src/state.rs track URI hover per
seat, wake on transitions and bind each drag to its original subscription.
The native clipboard implementation and its FFI are unchanged.

This third-party dependency is outside the workspace. On Linux, run its tests
and verify the shared dependency from the repository root with

```sh
cargo test --locked -p smithay-clipboard --lib
cargo tree --locked -i smithay-clipboard --depth 1
```

When refreshing, compare the manifest and both modified source files against the pinned source above.
Remove the patch and supplemental receiver once winit delivers the full
Wayland file drag lifecycle.
