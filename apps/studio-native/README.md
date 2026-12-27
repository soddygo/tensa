# Native Tensa Studio (`tensa-studio`)

A native desktop client for a running `tensa serve`, written in Rust on
[NSH](https://nsh.dev) 0.11 and talking to the same HTTP/SSE API as the web
Studio in `apps/studio`. It is its own Cargo workspace (excluded from the
tensa one): nothing here is built by `make build`, `make lint` or `make test`,
and the `tensa` binary gains no dependency from it.

## Run

```sh
tensa serve                       # in another terminal, on 127.0.0.1:8420
tensa studio                      # opens tensa-studio, found beside `tensa` or on PATH
make studio-native-run            # or from the source tree: cd apps/studio-native && cargo run
```

`tensa studio` (in `apps/cli`) only finds and starts the client: it passes
`--server <url>` (the CLI's `--url`) and `--api-key` when given. A missing
client names the build command; `--bin` or `TENSA_STUDIO_BIN` points at one
elsewhere.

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
and the streams are scripts, so no server is needed. The `nsh` CLI (0.11) is
only needed for the macOS tests and `nsh package`.

Two tests want a microphone, so they do not run by default: `cargo nextest run
--test microphone --run-ignored only` records a second on the default input and
checks the clip, and `nsh test --target macos Microphone.test.tsx` presses
Record and Stop on the Transcribe page against a running server
(`TENSA_SERVER_URL`). macOS asks for the microphone's permission the first
time.

## Package

```sh
nsh package --target macos        # -> .nsh/out/Tensa Studio.app
```

`nsh.json`'s `macos.infoPlist` carries what the packaged app asks the system
for: the microphone's usage description and the App Transport Security
exceptions that let it reach the server over plain HTTP. `cargo run` gets the
same keys from `Info.macos.plist`, embedded through the linker by `build.rs`;
it has no bundle identifier on purpose, as a bare executable with one makes
NSH start `UNUserNotificationCenter`, which aborts outside an app bundle.

## Layout

```text
src/lib.rs            the root component and the UI set
src/main.rs           the executable: the desktop backend of this OS
src/shell.rs          the rail of tabs, the telemetry bar, the selected page
src/store/            the state and what changes it: server config, runtime,
                      chat, users, settings, and one module per page (realtime,
                      speech and its F5-TTS workbench (f5tts), asr, music,
                      video, svg), with the root task runner and the job
                      follower in store/media.rs
src/api/              the server's API: JSON shapes (dto), request/response
                      calls (client), streams (sse, sse_reqwest), the three
                      chat protocols, and one module per capability (speech,
                      f5tts, media)
src/audio/            the player (NSH's AudioPlayer) and the microphone (cpal)
src/pages/            one file per tab (chat, realtime, speech, asr, music,
                      video, svg, runtime)
src/ui/               the app's components over nsh-base's look-less ones:
                      controls, fields of several lines as the web draws them,
                      its other pieces, the palette, parts, playback, icons
tests/flows.rs        the user's flows, headless
build.rs              links Info.macos.plist into the macOS executable
Info.macos.plist      the microphone's use and the ATS exceptions for `cargo run`
App.test.tsx          the macOS screenshots (needs `nsh` and a server)
```

## Status

Phases 0–3 of `clade:PLAN-110`:

- **Shell**: the rail of tabs, the telemetry bar (device, memory, models,
  jobs, stream state) and the user menu; light and dark. Any text on a page
  can be selected and copied, as a browser page's can; a right click opens
  the system's edit menu on it, and Open Link and Copy Link on a link in a
  reply. A field keeps what you type as typed — no correction, smart quotes
  or dashes, as in a browser.
- **Every clip**: the system's media controls follow it, as they follow a
  page's audio in a browser. Now Playing names the clip — a song by its
  title, a speech clip by what it says, a take by the words read, a file by
  its name — and the keyboard's and a headset's play, pause and stop reach
  the player. With nothing at hand the controls are let go.
- **Chat**: conversations kept on the server (new, rename, delete), starter
  prompts, up to four images attached to a message (picked or pasted, sent in
  each protocol and shown in its bubble, with Copy Image and Save Image
  As… on a right click), retry of the last reply, several
  users, the settings (the
  penalties and a JSON schema too), a model alias and a protocol per conversation
  (Anthropic messages, OpenAI chat completions or OpenAI responses), replies
  streamed as Markdown with a thinking block, automatic continuation, copy
  and fork; a saved state pins the conversation to continue from (under
  Responses the response itself when no state was saved), sent neither the
  history it encodes nor the system prompt, and forgotten as the
  conversations load; a reply's code blocks can be copied, downloaded and
  run — Python,
  Bash, Rust and Node in the server's sandbox (`POST /v1/sandbox/run`),
  JavaScript and TypeScript in a hidden web view's worker (the types stripped
  in-process by oxc), JavaScript also on the server's Node by the web's
  Execution runtime choice — with what they wrote under the reply, a Stop
  while it runs and a Clear output; an HTML, SVG, CSS or React (JSX/TSX)
  artifact opens in Preview, Split or Code — a web view of the page the web
  Studio builds, a React block compiled by oxc onto the web's offline mini
  React, the SVG engine for drawings — with the page's console under it, a
  Reload preview, the web's Expanded artifact view (Preview, Split or Code in
  a dialog of its own), its warning over an HTML block cut off before its
  closing tags, and a download of the markup.
- **Decide**: Strands Decider v2, the web Studio's page — the shared state
  (text, JSON or images, an image with Copy Image and Save Image As… on a
  right click), the questions drafted by kind (a choice, a yes/no,
  a score) with their instructions and options, and the decider's answers
  with every option's share (`POST /v1/decide`).
- **Realtime**: a full-duplex voice call with the Fish Realtime1-Mini agent
  over `WS /v1/realtime`: the microphone (`cpal`, resampled to the wire's
  24 kHz) goes up as PCM16, the reply's audio goes to the speaker, a
  barge-in or the Interrupt button cuts it; the events on a timeline; and
  the one-shot speech-in reasoning test of a WAV over `POST /v1/realtime/chat`.
- **Speech**: VoxCPM, IndexTTS or F5-TTS; the voice chosen from the server's
  presets, cloned voices, IndexTTS voices or F5-TTS profiles; the tone
  presets, pitch, CFG, steps and
  the rest of the advanced knobs; a reference clip; the clip played by NSH's
  `AudioPlayer` as the server streams it, saved as a WAV, and the history;
  the synthesis's status note and measures (`TTFA`, `RTF`, the audio's
  length, the memory) as the web's pills; Clone This Voice from the clip
  made last; ⌘+Enter on the `VoxCPM` text streams it whatever the toggle
  says. The engines and the IndexTTS workbench are the web's; so is the
  cloning wizard: the reference clip from the microphone (`cpal`, 16-bit
  mono WAV) or a file, Fast or High-Fidelity (with the clip's exact
  transcript), the name — and the voices saved, each to preview, use or
  delete; and the LoRA recording studio: datasets and clips, and the
  teleprompter booth at the list's right — the chosen clip with its
  delivery's tip, Record Clip / Stop & Inspect (Space), the saved take's
  quality and metrics with Clear Take, ← Prev / Next unrecorded / Replay
  (R), and Auto-replay / Auto-advance. The `F5-TTS` workbench is the web's
  too: the voice profiles the server keeps (a reference clip, its
  transcript and an optional `LoRA` adapter) and the one-shot reference; the
  form that saves a profile, from the microphone or a file; the steps, the
  guidance, the rate, the tail that skips it, `TeaCache`, the sway and the
  seed; the stream played live with its time to first audio and its
  realtime factor, or the WAV kept, summarised from the answer's headers;
  and the clips `F5-TTS` made.
- **Transcribe**: an audio file picked or the microphone recorded here
  (`cpal`, a WAV written by hand); the audio read as said and as written, one
  way (verbatim or clean), or a reference script placed on the words; the
  words' times and cost; the Verbatim vs Clean interactive diff (the removed
  fillers struck through in red, the normalized words green, each pressed to
  play from where it was said, the word playing in the brand's colour); the
  CutDesk filler spans, each a press to play from where it was said, tinted
  over the waveform with how many and how much they trim; copy; TXT, SRT,
  VTT and JSON exports; the server's history to load back or delete.
- **Music**: presets, lyrics, length, tempo, seed, mode; the job followed
  through `/v1/jobs/{id}/events`; the song played, saved to the library and
  deleted from it.
- **Video**: `LTX-2.5` and `Wan 2.2` (`I2V-A14B` FP8, `TI2V-5B`), the model
  chosen from those the server lists, each asked in its own words — quality
  presets, frames, rate, seed, two stages, sound and first/last frames
  (image-to-video) picked as files for `LTX`; a size, steps, guidance, a
  frame rate, a shift, a negative prompt and a first frame for `Wan`, whose
  steps, guidance and frame rate follow the model asked of until another is
  chosen or numbers of one's own are set; the MP4 played by the `video`
  element and saved.
- **SVG**: an image traced to markup as the model streams it, drawn by the
  SVG engine, copied or saved; Split Compare (the original under the vector,
  divided where the slider says), Vector Only or SVG Source, the zoom and
  the canvas's background.
- **Train**: the Fine-Tune Studio. What it reads: the recorded runs, two to
  four of their curves overlaid, a run replayed with its saved curve and
  Before/After samples, and the lab's session count and local run history.
  Its Quick Train wizard: the data pasted, uploaded, read from Hugging Face
  or a file, or written from an idea, then looked at and cleaned; the base
  model chosen from the server's presets or typed; a job started and
  followed by its event stream (its curve, its measures, a diagnosis in
  plain words); and once it finished, a new prompt asked of both weights,
  the adapter mounted for a live chat, fused into a standalone model,
  published to the Hugging Face Hub, and the run repeated as `train.yaml` or
  as a command. Its Advanced API Lab: a training session opened on a model
  and followed by what its stream says (its loss and gradient-norm curves,
  its events), a step run by hand and the adapter exported as a PEFT
  directory, and the base and the tuned weights sampled side by side.
- **Runtime**: load, unload, the jobs and the server's info.

- **CI**: a `studio-native` job in `.github/workflows/build.yml` checks the
  format, runs clippy with the pedantic lints and the tests on a macOS
  runner, without touching the tensa workspace; `studio-native-linux` runs
  the same gates on Ubuntu 24.04, failing softly until its first green run.
- **Packaging**: `nsh package --target macos` builds `.nsh/out/Tensa
  Studio.app`; the keys the app needs (microphone, HTTP to the server) are in
  `nsh.json`.

