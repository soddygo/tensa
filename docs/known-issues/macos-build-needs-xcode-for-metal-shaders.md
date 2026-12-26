# Known issue: a build from source on macOS needs Xcode for `xcrun metal` (the Command Line Tools do not have it)

Status: Open · Owner: build (`crates/metal-build`), not the native client · Date: 2026-12-26 · Reproduced: 1 / 1 on the machine below

## Summary

A build from source compiles the Metal shaders while the workspace is
built: the build scripts of the crates that ship them (`crates/ops`, and
`crates/tensor` since v0.11.0) go through `crates/metal-build`, which runs
`xcrun -sdk macosx metal` — first to probe what flags the compiler takes,
then to compile. `xcrun` finds `metal` only in Xcode's toolchain. On a Mac
whose `xcode-select` points at `/Library/Developer/CommandLineTools` — what
`xcode-select --install` leaves — the build stops at the first such crate
with

```
xcrun: error: unable to find utility "metal", not a developer tool or in PATH
```

This is not new in v0.11.0: `crates/ops` has built its shaders this way
since the unified GPU foundation. What was wrong was the guide:
`guides/architecture.md` asked for "Xcode CLI tools for `xcrun metal`",
which the Command Line Tools cannot satisfy. It asks for Xcode now.

## Workaround

Any one of these:

```bash
# For the one build:
DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer cargo build
# Or, once for the machine:
sudo xcode-select -s /Applications/Xcode.app/Contents/Developer
# Or, naming the compiler as `crates/metal-build` reads it:
TENSA_METAL_BIN="$(DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer xcrun -f metal)" cargo build
```

With either of the first two, `xcrun -f metal` prints a path under Xcode's
Metal toolchain and the build goes through.

## Environment

- macOS on Apple Silicon (M2 Max); `xcode-select -p` printed
  `/Library/Developer/CommandLineTools`, with Xcode installed at
  `/Applications/Xcode.app`
- tensa at v0.11.0 (`68c0229`), a debug `cargo build` of the server

## Not fixed here

The build scripts could look for `metal` where Xcode is when `xcode-select`
points elsewhere, or stop with a message that says what to install or which
variable to set. That belongs to `crates/metal-build`, in its own change.
