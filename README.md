<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/logo-white.svg">
    <img src=".github/logo-black.svg" alt="Odist" width="280">
  </picture>
</h1>

A fast structured document editor built for writers, students, ttrpg designers and keyboard-centric power users.

The [web page of Odist](https://superarsenic.github.io/odist/) has the downloads, a gallery and a [guide to extensions](https://superarsenic.github.io/odist/extensions.html).

Odist is built with [Rust](https://rust-lang.org) and [GPUI](https://gpui.rs).

- [Download](#download)
- [First steps](#first-steps)
- [Your files](#your-files)
- [Build Odist](#build-odist)
  - [Windows](#windows)
  - [Linux](#linux)
  - [macOS](#macos)
- [Make a release program](#make-a-release-program)
- [Do the tests](#do-the-tests)
- [Problems and ideas](#problems-and-ideas)
- [Inspirations](#inspirations)
- [Licence](#licence)

<img width="2400" height="1500" alt="The chapter Tables in the dark colour scheme, with the table settings on the right" src=".github/tables.png" />
<img width="2400" height="1500" alt="The chapter Import and export, with a table of the formats PDF, Word, LibreOffice, Markdown, plain text and JSON" src=".github/import-and-export.png" />
<img width="2400" height="1500" alt="The chapter Pages and columns in the colour scheme Naysayer, with the page settings on the right" src=".github/pages-and-columns.png" />

## Download

Test versions are on the [releases page](https://github.com/superarsenic/odist/releases).

| System | File |
|---|---|
| Windows 11, x86-64 | `odist-windows-x86_64.exe` |
| Windows 11, ARM | `odist-windows-arm64.exe` |
| Linux, x86-64, with glibc 2.36 or newer | `odist-linux-x86_64` |
| macOS, Apple silicon | `Odist-macos-arm64.zip` |
| macOS, Intel | `Odist-macos-x86_64.zip` |

Odist is one file. You do not install it. On Linux, make the file executable before you start it: `chmod +x odist-linux-x86_64`.

These are test versions. Keep a backup of your work.

The [code signing policy](CODE_SIGNING_POLICY.md) tells who approves signed files, what Odist sends over the internet and how to remove Odist.

## First steps

1. Start Odist.
2. Click **Sample project** on the welcome screen. This project shows the functions of Odist.
3. Push `Ctrl+Shift+P` to see all commands and their keys.

## Your files

- A project is a folder on your computer. Each chapter is one `.odist` file in this folder.
- Odist can export PDF, Word, LibreOffice, Markdown, plain text and JSON. It can import Word, LibreOffice, Markdown and JSON.
- Odist can make a new project from an Obsidian vault. To export for Obsidian, select Markdown and **Write for Obsidian** in the export window.
- To print a chapter, use **Print…** in the menu File. Odist makes a PDF and opens it in your program for PDF files.
- Odist connects to GitHub only to look for a new version. It does this when you use the command **Update Odist**. It also does this at each start if you set **Look for a new version** to on in Preferences.

## Build Odist

The file `rust-toolchain.toml` contains the necessary Rust version. [rustup](https://rustup.rs) installs this version automatically. The first build compiles all libraries and can take many minutes.

### Windows

1. Install [rustup](https://rustup.rs) and the Visual Studio build tools for C++.
2. Get the source and start Odist:

   ```powershell
   git clone https://github.com/superarsenic/odist.git
   cd odist
   cargo run --release --locked --package odist-app
   ```

### Linux

1. Install the compiler tools and the libraries.

   On Arch Linux, use this command. If `rustup` conflicts with `rust`, let it replace `rust`.

   ```bash
   sudo pacman -Syu --needed base-devel git rustup clang lld mold \
       fontconfig freetype2 wayland libxkbcommon libxkbcommon-x11 libxcb \
       vulkan-icd-loader mesa
   ```

   On Debian 13 and Ubuntu 26.04, first install [rustup](https://rustup.rs) from its own page. Then use this command:

   ```bash
   sudo apt install build-essential clang lld mold git curl pkg-config \
       libfontconfig-dev libfreetype-dev libwayland-dev libxkbcommon-dev \
       libxkbcommon-x11-dev libxcb1-dev libvulkan1 mesa-vulkan-drivers
   ```

   On Fedora 45, first install [rustup](https://rustup.rs) from its own page. Then use this command:

   ```bash
   sudo dnf install gcc gcc-c++ make clang lld mold git curl pkgconf-pkg-config \
       fontconfig-devel freetype-devel wayland-devel libxkbcommon-devel \
       libxkbcommon-x11-devel libxcb-devel vulkan-loader mesa-vulkan-drivers
   ```

2. Install the Vulkan driver for your graphics card. The commands for Debian, Ubuntu and Fedora include the drivers for AMD and Intel. On Arch Linux, install `vulkan-radeon` for AMD, `vulkan-intel` for Intel or `nvidia-utils` for NVIDIA.

3. Get the source and start Odist:

   ```bash
   git clone https://github.com/superarsenic/odist.git
   cd odist
   rustup toolchain install
   cargo run --release --locked --package odist-app
   ```

We test Odist on Arch Linux and build the release program on Debian 12. For Debian 13, Ubuntu and Fedora, we examined only the names of the packages.

### macOS

1. Install Xcode and [rustup](https://rustup.rs).
2. Get the source and make the program:

   ```bash
   git clone https://github.com/superarsenic/odist.git
   cd odist
   cargo xtask package
   ```

The program is `dist/macos/Odist.app`. We build it on macOS 15 with Apple silicon.

## Make a release program

This command makes a program with the licence texts of all libraries. It puts them in the folder `dist`.

```
cargo xtask package
```

A program from `cargo build` does not contain these texts. Do not give such a program to other persons.

## Do the tests

```
cargo test --workspace --locked
```

On Windows, `./check.ps1` also examines the format and the code. If you have Docker Desktop, `docker/linux.ps1 check` does the same for Linux.

## Problems and ideas

Write an [issue](https://github.com/superarsenic/odist/issues). Tell us your system, the version of Odist and the steps that cause the problem. The command **About Odist** shows the version.

We do not accept pull requests.

## Inspirations

These programs inspired Odist:

- [LibreOffice](https://www.libreoffice.org)
- [Zed](https://zed.dev)
- [Neovim](https://neovim.io)
- [Typst](https://typst.app)

## Licence

Odist is free software. The source has the licence [GNU GPL, version 3 or later](LICENSE). You can use, change and share Odist. If you share a changed version, you must also give its source with the same licence. Odist comes without a warranty.

The licence does not include the name Odist, the logo and the icons. If you share a changed version, give it a different name and a different icon.

Odist uses libraries and fonts of other persons. Their licence texts are in the window **About Odist**.

Odist is an independent project. Word, Obsidian, LibreOffice and other names are trademarks of their owners, who are not connected with Odist.
