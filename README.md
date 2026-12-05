# rustreal

> **We are actively looking for contributors.**
> rustreal is an early prototype and there is a lot of interesting work left:
> rendering, the Bevy runtime, the C++ scripting layer, Unreal interoperability,
> platform support, tests and documentation. Issues and pull requests are welcome.

rustreal is an experimental, prototype version of an Unreal Engine-like editor and
game runtime written in Rust. It is an independent project: it is **not** a port,
fork, build or official product of Unreal Engine or Epic Games.

The editor uses `egui`/`eframe`; the Play window uses Bevy. Projects can be stored
in a Unreal-compatible folder layout (`.uproject` + `Content` + GVAS save data) or
in rustreal's own single-file binary format, `.rrpf`.

## Current status

This is a prototype, not a production engine. The following parts work today:

- **Editor UI** with a compact tabbed dock: Explorer, Properties, Viewport, Output,
  Content, Scripts, Animation and UI.
- **Scene editing**: add primitives and Unreal-style actors, rename, duplicate,
  delete, hide, re-parent into folders, edit transforms and colors.
- **Selection**: Shift/Alt/Cmd-click multi-selection in the viewport and the
  Explorer tree, a white marquee selection rectangle, `Cmd/Ctrl+A`, `Escape`,
  multi-object Properties summary and selection count in the status bar.
- **Camera**: Godot-style free fly camera (`RMB` + `WASD/QE`), mouse-wheel fly
  speed, `Alt+Wheel` orbit zoom, inertia/glide, MMB orbit, Shift+MMB pan, focus,
  and the cursor is hidden while the camera is being rotated.
- **Project formats**:
  - Unreal-compatible folder: `.uproject`, `Content`, GVAS/`.sav`, C++ scripts,
    images and mesh source files.
  - `.rrpf`: a single binary file containing the scene/map, actors, folders,
    animations, C++ scripts, images, imported meshes, sky settings and 2D UI,
    protected by a checksum. Older `.rrpf` v1 files are still readable.
- **Import/export**: import an existing `.uproject`, export a rustreal project to
  a Unreal-compatible folder, and save a copy as `.rrpf`.
- **3D asset import** through `russimp`/Assimp: `.obj`, `.gltf`, `.glb`, `.fbx`,
  `.blend` and other Assimp-supported formats. Imported meshes can be placed as
  `StaticMeshActor`s; embedded textures are extracted into image assets.
  `.glb` is the most reliable self-contained option.
- **Images**: import from the Content panel or drag and drop from Finder. Dropping
  an image onto an actor assigns it as the actor texture.
- **Sky**: a default gradient sky with sun settings, saved with the project and
  rendered in the editor.
- **2D UI/text**: Text, Button, Image and Panel widgets on a 1920×1080 canvas,
  draggable with a properties inspector, white selection outlines, live editing,
  and a Render preview that overlays the UI on the 3D viewport.
- **Animation Editor (prototype)**: clips, duration, timeline, transform keys for
  Location/Rotation/Scale, playback preview, and persistence in both project
  formats.
- **Play**: saves the project and launches a **separate Bevy window** with the
  scene, imported meshes, lights, sky color and UI text/buttons/panels.
  Play/Pause/Stop control the child process; closing the game window returns the
  editor to Stopped.
- **C++ tooling**: scripts in `Content/Scripts` can be checked for syntax and
  diagnostics through libclang.
- **macOS application bundle** via `scripts/make_app.sh`, including the required
  Assimp dylib.

Current limitations, stated explicitly:

- The editor viewport still uses rustreal's own projected renderer; the planned
  `three-d` viewport is not wired in yet.
- The Bevy player does not yet run C++ gameplay scripts or a full physics
  simulation, and UI images in the player are placeholders.
- Native UMG Widget Blueprints / `.uasset` are not generated. UI is currently
  stored as project data and rendered by the editor/player. Generating real UMG
  assets requires Unreal Editor tooling.
- "Unreal-compatible" means the project layout, `.uproject` metadata, GVAS save
  data and exported source assets are compatible at the file level. It does not
  mean API-level or binary asset-level compatibility with every Unreal feature.
- macOS is the only supported platform right now.

## Planned / future work

- Full synchronization with the Epic Games / Unreal Engine API and tooling where
  that is technically and legally possible.
- A complete scene/actor tree and support for adding all Unreal Engine object
  types.
- A more advanced renderer and viewport (including the `three-d` editor viewport
  and a richer Bevy runtime).
- C++ ABI and runtime loading of gameplay scripts.
- Native Unreal UI export through Unreal-side tooling (Python/Slate/UMG) instead
  of trying to write UMG `.uasset` files directly from Rust.
- Linux and Windows 10+ support.

## Platform support

| Platform | Status |
| --- | --- |
| macOS | Supported (current development platform) |
| Linux | Planned |
| Windows 10+ | Planned |

## Building and running (macOS)

Prerequisites:

- Rust (edition 2024-compatible toolchain).
- Xcode Command Line Tools, including `clang` and `libclang` for the script
  checker.
- Assimp for 3D import. On Homebrew: `brew install assimp`.

Commands:

```bash
cargo run
cargo test
cargo build --release
```

To build the macOS application bundle with the bundled Assimp dylib:

```bash
bash scripts/make_app.sh
open "target/rustreal.app"
```

`rustreal` can also open a project from the command line:

```bash
rustreal /path/to/MyProject.rrpf
rustreal /path/to/UnrealProject
```

The Bevy player can be launched directly with:

```bash
rustreal --play /path/to/MyProject.rrpf
```

## Rights and licensing

- The rustreal source code is licensed under the **GNU General Public License
  version 3.0 (GPL-3.0)**. See [`LICENSE.txt`](LICENSE.txt).
- The Unreal Engine editor icons and other Unreal Engine assets used by this
  project belong to **Epic Games, Inc.** They are **not** covered by the GPL and
  are not released under an open license. See
  [`assets/LICENSE-UNREAL-ICONS.txt`](assets/LICENSE-UNREAL-ICONS.txt) and the
  Unreal Engine End User License Agreement. If Epic Games requests their removal,
  they will be removed.
- "Unreal", "Unreal Engine" and related marks are trademarks or registered
  trademarks of Epic Games, Inc.
- **rustreal is not affiliated with, sponsored by, endorsed by or made by Epic
  Games or Unreal Engine.** It is an independent prototype.
- The vendored icon-site helper code under `assets/` is MIT-licensed separately
  (see [`assets/LICENSE`](assets/LICENSE)); that license does not apply to the
  Unreal Engine icons.
- The bundled IBM Plex Mono font is licensed under the **SIL Open Font License
  1.1** (see [`assets/fonts/OFL-IBMPlexMono.txt`](assets/fonts/OFL-IBMPlexMono.txt)).

## Dependencies and licenses

Direct Rust dependencies:

| Dependency | Version | License |
| --- | --- | --- |
| `egui` | 0.38 | MIT OR Apache-2.0 |
| `eframe` | 0.38 | MIT OR Apache-2.0 |
| `bevy` | 0.20.1 | MIT OR Apache-2.0 |
| `three-d` | 0.19.0 | MIT |
| `rapier3d` | 0.36.1 | Apache-2.0 |
| `russimp` (Assimp bindings) | 3.2.1 | BSD-3-Clause (Assimp license) |
| `clang-sys` | 1.9.1 | Apache-2.0 |
| `uasset` | git | MIT OR Apache-2.0 |
| `uesave` | 0.7.1 | MIT |
| `image` | 0.25 | MIT OR Apache-2.0 |
| `rfd` | 0.18 | MIT |
| `rand` | 0.10 | MIT OR Apache-2.0 |
| `serde` | 1 | MIT OR Apache-2.0 |
| `serde_json` | 1 | MIT OR Apache-2.0 |
| `log` | 0.4 | MIT OR Apache-2.0 |
| `libc` | 0.2 | MIT OR Apache-2.0 |
| `muda` | 0.22 | Apache-2.0 OR MIT |
| `objc2` | 0.6 | MIT |

Native and system dependencies:

| Dependency | License / terms |
| --- | --- |
| Assimp (Open Asset Import Library) | BSD-3-Clause |
| libclang / Clang / LLVM | Apache-2.0 WITH LLVM-exception |
| macOS SDK and system frameworks | Apple SDK license terms |
| IBM Plex Mono | SIL Open Font License 1.1 |
| Unreal Engine editor icons | Epic Games / Unreal Engine EULA; not open source |

The complete resolved Rust dependency graph, including transitive crates, is
pinned in [`Cargo.lock`](Cargo.lock). Transitive crates remain under their own
licenses (the majority are MIT and/or Apache-2.0); their license texts are
distributed with the crates in the Cargo registry. The table above lists the
direct dependencies and the native libraries that are linked or bundled.

## Made by

This product was made by **Py of PU** with the use of neural networks.

## Contributing

Contributions are welcome, especially in these areas:

- renderer and viewport work (including the planned `three-d` integration);
- Bevy runtime, physics and asset loading;
- C++ ABI, script compilation and hot reload;
- Unreal interoperability and UI export through Unreal-side tooling;
- Linux and Windows support;
- tests, profiling, documentation and example projects.

Please keep the project buildable and run `cargo fmt --check` and `cargo test`
before opening a pull request. Do not add proprietary Epic Games assets or code
that you do not have the right to redistribute.
