# Sanat

A fast, keyboard-driven structured document editor for writers, TTRPG creators and keyboard-centric power users.

This branch (`rust_rewrite`) is the rewrite in Rust with gpui, for Windows and Linux first and macOS after that. The finished C++ version is on `main` and is the reference for how everything behaves. It was called scribe, and the crates, the program file and the folders of this version still are.

| Where | What |
|---|---|
| [SPEC.md](SPEC.md) | What the Rust version is, how it is built, and in which order |
| [docs/progress.md](docs/progress.md) | What is done, what comes next, open problems |
| [docs/parity.md](docs/parity.md) | Every feature it needs to match the C++ version, and its milestone |
| [docs/stack.md](docs/stack.md) | Why Rust and not Odin, why these libraries, and the measurements behind it |
| [docs/licensing.md](docs/licensing.md) | Licence policy and every dependency |

## Building

### On Windows

With [rustup](https://rustup.rs) and the Visual Studio build tools:

```powershell
./check.ps1                         # format, lints and all tests
./check.ps1 -Package scribe-core    # the same for one crate
cargo run --package scribe-app
cargo xtask package                 # release program and licence texts in dist/windows
```

The first `cargo xtask package` builds `cargo-about` inside the target folder.

An older Rust that is installed without rustup ignores `rust-toolchain.toml`. If it comes first in `PATH`, call `%USERPROFILE%\.cargo\bin\cargo.exe`.

### On Linux

1. Install the compiler tools and libraries.

   Arch Linux. If `rustup` conflicts with `rust`, let it replace `rust`.

   ```bash
   sudo pacman -Syu --needed base-devel git rustup clang lld mold \
       fontconfig freetype2 wayland libxkbcommon libxkbcommon-x11 libxcb \
       vulkan-icd-loader mesa
   ```

   Debian 13 and Ubuntu 26.04, with [rustup](https://rustup.rs) installed from its own page:

   ```bash
   sudo apt install build-essential clang lld mold git curl pkg-config \
       libfontconfig-dev libfreetype-dev libwayland-dev libxkbcommon-dev \
       libxkbcommon-x11-dev libxcb1-dev libvulkan1 mesa-vulkan-drivers
   ```

   Fedora 45, with [rustup](https://rustup.rs) installed from its own page:

   ```bash
   sudo dnf install gcc gcc-c++ make clang lld mold git curl pkgconf-pkg-config \
       fontconfig-devel freetype-devel wayland-devel libxkbcommon-devel \
       libxkbcommon-x11-devel libxcb-devel vulkan-loader mesa-vulkan-drivers
   ```

2. Sanat draws with Vulkan, so the graphics card needs its driver. Debian, Ubuntu and Fedora get those for AMD and Intel above. On Arch, install `vulkan-radeon` for AMD, `vulkan-intel` for Intel or `nvidia-utils` for NVIDIA. Without a graphics card, `vulkan-swrast` draws with the processor.

3. Get the code and start the program. `rustup` installs the Rust version named in `rust-toolchain.toml`.

   ```bash
   git clone -b rust_rewrite https://github.com/superarsenic/scribe-.git scribe-rust
   cd scribe-rust
   rustup toolchain install
   cargo run --release --locked --package scribe-app
   ```

The first build compiles every dependency and takes a while. The program is then `target/release/scribe-app`.

```bash
cargo test --workspace --locked     # all tests
cargo xtask package                 # release program and licence texts in dist/linux
```

The automatic checks build on Arch Linux. For Debian, Ubuntu and Fedora only the package names were checked.

### For Linux, from Windows

With Docker Desktop running. The source is mounted read-only and copied inside; the build stays in a Docker volume named after the folder.

```powershell
docker/linux.ps1 check              # format, licences, lints and all tests
docker/linux.ps1 test -p scribe-core
docker/linux.ps1 deny               # licences for Windows and Linux
docker/linux.ps1 run                # opens the Linux app on the Windows desktop
docker/linux.ps1 run -Display x11
docker/linux.ps1 build              # release program and licence texts in dist/linux
docker/linux.ps1 shell
```
