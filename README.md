# Function String Associate

A [Binary Ninja](https://binary.ninja/) and [IDA Pro](https://hex-rays.com/ida-pro)
plugin to associate strings with the functions that reference them.

## Description

This plugin scans all strings in a binary and identifies where they are
referenced in the code (both direct and indirect references). It then:

1. Adds a comment at the instruction or data reference location indicating the
   string content.
2. Adds a summary comment to the function itself, listing all strings it
   references.
3. Propagates these comments to data references (like vtables) that point to the
   function.

## Features

- **Automated String Correlation**: Quickly see what strings a function uses
  without manually tracing references.
- **Reference Tagging**: Marks specific instructions that reference strings.
- **Summary Comments**: Functions get a "strings: ..." comment for a quick
  overview.
- **Indirect Reference Support**: Handles strings referenced via data pointers.

## Installation

The repository is a Cargo workspace:

| Crate         | Contents                                                        |
|---------------|-----------------------------------------------------------------|
| `crates/core` | String association and comment handling                         |
| `crates/binja`| Binary Ninja plugin                                             |
| `crates/ida`  | IDA Pro 9.5 plugin (Rust, with a thin C++ layer for the IDA UI) |

### Binary Ninja

1. Clone the repository.
2. Build the plugin:
   ```bash
   cargo build --release -p binja-function-string-associate
   ```
3. Copy `target/release/libbinja_function_string_associate.so` to your Binary Ninja plugins folder:
    - **Linux**: `~/.binaryninja/plugins/`
    - **macOS**: `~/Library/Application Support/Binary Ninja/plugins/`
    - **Windows**: `%APPDATA%\Binary Ninja\plugins\`

### IDA Pro

Requires the [IDA SDK](https://github.com/HexRaysSA/ida-sdk) matching your IDA
version (tag `v9.5.0-release` for IDA 9.5) and a C++17 compiler.

1. Point the build at the SDK:
   ```bash
   export IDASDK=/path/to/ida-sdk/src
   ```
2. Build the plugin:
   ```bash
   cargo build --release -p ida-function-string-associate
   ```
   Cross-compile the Windows build from Linux with
   [cargo-xwin](https://github.com/rust-cross/cargo-xwin):
   ```bash
   cargo xwin build --release --target x86_64-pc-windows-msvc -p ida-function-string-associate
   ```
3. Copy the plugin to your IDA plugins folder:
    - **Linux**: `target/release/libida_function_string_associate.so` to `~/.idapro/plugins/function_string_associate.so`
    - **macOS**: `target/release/libida_function_string_associate.dylib` to `~/.idapro/plugins/function_string_associate.dylib`
    - **Windows**: `target\release\ida_function_string_associate.dll` to `%APPDATA%\Hex-Rays\IDA Pro\plugins\function_string_associate.dll`

## Usage

### Binary Ninja

1. Open a binary in Binary Ninja.
2. Right-click or use the Command Palette (`Ctrl+P` or `Cmd+P`).
3. Select **Function String Associate > Apply**.
4. A settings dialog will appear. Choose whether to apply comments to:
    - **Function calls/references**: Direct string usage in code.
    - **Indirect references**: Strings referenced via data pointers (vtables).
    - **Function starts**: Summary comments listing all strings used by the
      function.
5. Click OK to process the binary.
6. Select **Function String Associate > Clear** to remove the comments added by
   the plugin.

### IDA Pro

1. Open a binary in IDA.
2. Select **Edit → Plugins → Function String Associate → Apply** and choose
   the same options as above.
3. Instruction and data references get regular comments; the `strings: ...`
   summary becomes a repeatable function comment, so it also shows at call
   sites.
4. Select **Edit → Plugins → Function String Associate → Clear** to remove
   them. Only comment parts starting with `string: ` or `strings: ` are
   removed; other comments are kept.

IDA's string list (the Strings window settings) decides which strings are
considered.

## License

This project is licensed under the [GNU General Public License v3.0](LICENSE).
