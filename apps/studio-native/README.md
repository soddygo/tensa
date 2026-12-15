# Native Tensa Studio (`tensa-studio`)

A native desktop client for a running `tensa serve`, written in Rust on
[NSH](https://nsh.dev) 0.9 and talking to the same HTTP/SSE API as the web
Studio in `apps/studio`. It is its own Cargo workspace (excluded from the
tensa one): nothing here is built by `make build`, `make lint` or `make test`,
and the `tensa` binary gains no dependency from it.

## Run

```sh
tensa serve                       # in another terminal, on 127.0.0.1:8420
make studio-native-run            # = cd apps/studio-native && cargo run
```

| Option | Default | |
|---|---|---|
| `--server <url>` | `http://127.0.0.1:8420` | The server's base URL (`TENSA_SERVER_URL`). |
| `--api-key <key>` | none | Sent as `Authorization: Bearer` (`TENSA_API_KEY`). |
| `--width` / `--height` | `1280` / `820` | The window's size. |

`make studio-native-build` builds the release binary `target/release/tensa-studio`.

## Check and test

```sh
make studio-native-check          # rustfmt (nightly) and clippy with pedantic lints
make studio-native-test           # cargo nextest run, then the doc tests
```

The tests run the real engine headless (`nsh-testing`): the network is a stub
and the streams are scripts, so no server is needed. The `nsh` CLI (0.9) is
only needed for `nsh test --target macos` (screenshots) and `nsh package`.

## Layout

```text
src/lib.rs       the root component and the UI set
src/main.rs      the executable: the desktop backend of this OS
src/shell.rs     the rail of tabs, the telemetry bar, the selected page
src/store.rs     the state and what changes it: server config, runtime, chat
src/api/         the server's API: JSON shapes, request/response calls, SSE
src/pages/       one file per tab (chat, runtime)
src/ui/          the app's components over nsh-base's look-less ones, icons
tests/flows.rs   the user's flows, headless
```

## Status

Phases 0–1 of `specs/native-studio-impl-plan.md`: the shell with the Tensa
theme; the Chat page with the conversation list (new, rename, delete; saved on
the server), several users, the settings, a model alias and a protocol per
conversation (Anthropic messages, OpenAI chat completions or OpenAI
responses), replies streamed as Markdown with a thinking block, automatic
continuation when a reply runs out of tokens, copy and fork; the Runtime page
with load, unload, the jobs and the server's info. The other tabs come next.
