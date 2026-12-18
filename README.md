<p align="center">
  <img src="Assets/rs/icon.png" width="128" alt="WaveDude Next logo">
</p>

<h1 align="center">WaveDude Next (Rust)</h1>

<p align="center">
  A Rust port of <a href="https://github.com/wavedudenext/WaveDudeNext">WaveDude Next</a>, a 2D wave-equation simulator for optics.<br>
  Now with an advanced circuit designer for building optical logic and Metal shader support. 
</p>

<p align="center">
  <img src="Assets/rs/NAND.png" alt="A Kerr ring resonator NAND gate, simulated">
</p>

## Porting details

The simulator is rewritten in Rust, with the same numerics (still undergoing review). It runs natively on macOS (Apple Silicon + Metal, tested), and on Linux and Windows (untested) through wgpu .

| Crate           | Role                                                                 |
| --------------- | -------------------------------------------------------------------- |
| `wavedude-core` | Project model, scene painter, CPU engine, probes, circuit flattening |
| `wavedude-gpu`  | wgpu compute engine                                                  |
| `wavedude-app`  | egui/eframe application                                              |

The Rust workspace is in [`WaveDudeNext-rs/`](WaveDudeNext-rs). Keeping the original C# sources in the repository for reference and easier fork sync for now (might delete later).

Some new example projects are in [`WaveDudeNext-rs/examples`](WaveDudeNext-rs/examples).

## Install and build

You need the [Rust toolchain](https://rustup.rs) and optionally a GPU with Metal, Vulkan or DirectX 12 support. Without a usable GPU the simulation falls back to the CPU engine which can be significantly slower.

| Platform    | Requirements                                                                                                                                                                                                                      |
| ----------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **macOS**   | macOS on Apple Silicon or Intel, Xcode command line tools (`xcode-select --install`). The app bundle script also needs Xcode 26 or later for `actool`, which compiles the icon.                                                   |
| **Linux**   | A C compiler and linker (`build-essential`), `pkg-config`, X11 or Wayland development libraries (`libxkbcommon-dev`, `libwayland-dev`, `libx11-dev`, `libxcb1-dev`), and a Vulkan driver (`mesa-vulkan-drivers` or the vendor's). |
| **Windows** | Visual Studio Build Tools with the "Desktop development with C++" workload (MSVC linker and Windows SDK), and a DirectX 12 or Vulkan capable graphics driver.                                                                     |

Only macOS on Apple Silicon (Metal) has been tested so far. The Linux and Windows lines are the dependencies of the egui and wgpu stack, not a tested result.

```
git clone https://github.com/mrztti/WaveDudeNext-rs
cd WaveDudeNext-rs/WaveDudeNext-rs

# build and run
cargo run --release -p wavedude-app

# or build only; the binary is target/release/wavedude
cargo build --release -p wavedude-app

# install the binary into ~/.cargo/bin
cargo install --path crates/wavedude-app

# run the tests
cargo test --release --workspace
```

On macOS, build a double-clickable app bundle with its icon (needs Xcode's command line tools):

```
crates/wavedude-app/macos/bundle.sh
open "target/bundle/WaveDude Next.app"
```

Drag the bundle into `/Applications` to install it.

## What is new

- **Multi-platform:** Rust with egui available for MacOS users (yay!), with GPU simulation through wgpu (Metal on macOS) and a CPU fallback.

- **Kerr ring resonator** with response time, for nonlinear switching
- **Amplifier part** with a gain in dB, for restoring the signal between stages

- **Circuit designer**: lay out fibres, parts and sources on a design canvas with handles, snapping and cell lines with auto I/O connection between composable blocks.

- **Blocks**: package a circuit as a reusable block with named ports, nest blocks, and wire them together, laying the groundwork for hopeful more complex simulations.
- **Block library:** stored in the app data folder, with import and export of blocks. Sample lib and also user managed lib.

<p align="center">
  <img src="Assets/rs/design1.png" width="100%" alt="A half adder in the design view">
  <img src="Assets/rs/design2.png" width="100%" alt="Editing a block and the block menu">
</p>

- **Built-in blocks**: laser input, output, OR coupler, Kerr NAND, Kerr NOR, ring latch, half adder and full adder
- **Inputs on the left, outputs on the right** in every built-in block, so stages chain naturally
- **Fibre editing**: add or remove nodes from the properties form or the context menu

- **New examples**: ring latch, half adder and full adder (36 to 38)
    <p align="center">
      <img src="Assets/rs/XOR.png" width="100%" alt="An optical XOR gate, simulated">
    </p>

- **Persistent settings** and recent files in the app data folder
- **macOS app bundle** with a proper icon

## Credits

- **WaveDude Next** by Alexander Gräf, the project this is a port of: [github.com/wavedudenext/WaveDudeNext](https://github.com/wavedudenext/WaveDudeNext)
- **Wave Dude 2D** by Jeroen Vleggaar ([Huygens Optics](https://www.youtube.com/@HuygensOptics)), whose numerics and ideas started it all
- **WaveSimulator2D** by 0x23 (Diffraction Limited), which the original numerics followed

The Rust port is by [mrztti](https://github.com/mrztti).

## License

Licensed under the **GNU General Public License, version 3 or later** (GPL-3.0-or-later), the same as the original. See [LICENSE.md](LICENSE.md).

This program is distributed in the hope that it will be useful, but without any warranty, without even the implied warranty of merchantability or fitness for a particular purpose.

