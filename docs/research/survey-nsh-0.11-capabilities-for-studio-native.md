# Survey: which of NSH 0.11's new capabilities the native Studio should take

Status: Done · Owner: studio-native · Date: 2026-12-25 · Outcome: **ONE-TO-TAKE**: `MediaSession`, for the clip player; everything else is in by the upgrade, comes with it, or does not apply

## Question

The client moved from NSH 0.10.1 to 0.11.0 for its breaking changes alone
(`0bd92c1`: the file dialogs, Windows' spell-check). The release also lists
new capabilities for app authors. **Which are worth taking, with the web
Studio as the parity standard?**

## Method

- The [release notes](https://github.com/longbridge/nsh/releases/tag/v0.11.0),
  then the 0.11.0 crates in the Cargo registry: `nsh-core`'s
  `media_session.rs`, `element/ambient.rs`, `core/components.rs` and
  `runtime/media_session.rs`; the `media_session.rs` of the Apple, Windows
  and Linux platforms; `nsh-testing`'s headless speaker.
- For each capability, what the web Studio (`apps/studio/src`) uses that
  matches it, and what the client (`apps/studio-native/src`) uses of the
  API.
- A throwaway headless probe on the client's own harness (not kept): what
  the engine lets a Rust app do with a media session when no platform is
  under it.

## Findings

### 1. `MediaSession` is a parity gap, and the one to take

**The web Studio has the system's media controls without asking.** Every clip
it plays is an `<audio>` element: the waveform player
(`components/studio/WaveformPlayer.tsx`, on the Transcribe and Music pages
and the two speech workbenches), the speech workbenches' clip lists, the
music library's songs. The Video page's clip is a `<video>` element. Nothing
in `apps/studio/src` touches `navigator.mediaSession`, and nothing needs to:

> When a website is playing audio or video, users automatically get media
> notifications either in the notification tray on mobile, or the media hub
> on desktop. The browser does its best to show appropriate information by
> using the document's title and the largest icon image it can find.
>
> The "play/pause" icon is always shown in a media notification and the
> related media events are handled automatically by the browser.
>
> — web.dev, *How to customize media notifications* and *Media Session*

So on the web a headset's button or the keyboard's media key pauses a song
the Studio plays, and the system's Now Playing names the Studio.

**The web's streams are not in it.** The live TTS stream
(`lib/audioUtils.ts`, `createStreamingPcmPlayer`) and the Realtime page play
through Web Audio, which Chromium surfaces only when the page sets
`playbackState` itself (as
[w3c/mediasession#378](https://github.com/w3c/mediasession/issues/378)
records); the Studio does not. They stay out of the client's session too,
which leaves the live TTS playback as it is.

**The client has nothing of the kind, and one place to add it.** Every clip
goes through the one `AudioPlayer` of `src/audio/playback.rs` (`play`,
`toggle`, `pause`, `resume`, `stop`, and the `view()` signals: the clip's id,
its state, where it is and how long it is): the music page's songs and the
clips it has just made, the speech page's clips and voice references, the
Transcribe page's waveform, the recording studio's takes. The live TTS
stream and Realtime play through `PcmPlayer`, raw PCM, and are not this
player.

**The Video page is a second, smaller gap.** It plays the clip on its stage
through NSH's `video` element, as the web's does (controls, autoplay, loop),
and nothing publishes that to the system. The element reports load,
progress, end, buffer and error, but not a play or pause made with its own
controls, so a session built on it could say *playing* of a paused clip. It
is left out (under *Decision*).

**What 0.11.0 gives.**

| Call | What it does |
| --- | --- |
| `set_media_metadata(Option<MediaMetadata>)` | The title, the artist, the album. |
| `set_media_playback_state(..)` | `None`, `Playing` or `Paused`. |
| `set_media_action_handler(action, f)`, `clear_media_action_handler(action)` | What a press of `Play`, `Pause` or `Stop` does. A handler belongs to the owner it was set under. |
| `media_metadata()`, `media_playback_state()` | What was set, read back. |

A press arrives as the root's `EventKind::MediaSession` with the action's
name. A combined play/pause key (a headset's, Apple's
`togglePlayPauseCommand`, MPRIS `PlayPause`) asks `Pause` while the state is
`Playing`, and `Play` otherwise. There is no artwork, no elapsed time or
length (so no scrubber), no seeking, no next or previous. Every desktop the
client builds for implements it: `MPNowPlayingInfoCenter` and
`MPRemoteCommandCenter` on macOS, `SystemMediaTransportControls` on Windows,
MPRIS on Linux. The client declares no `capabilities` in `nsh.json`; the
grant for an app without a declaration includes `mediaSession`.

**It can be built and verified headless.** The probe, on the client's
harness:

- ✅ Metadata and a state set from an effect are read back from a component:
  `title: "Probe song"`, `artist: "Tensa"`, `Playing`.
- ✅ Handlers set in a component run when the test makes the call a platform
  makes, `engine.control().dispatch_event(ROOT_ID, EventKind::MediaSession,
  action.payload())`: six presses of `Play`, `Pause` and `Stop`, six runs.
- ⚠️ `Screen::commands()` records no `Command::MediaSession`: with no
  platform under it nothing is forwarded. A test reads the session's
  snapshot, which is the engine thread's own (the probe rendered it as
  text), or the client's state.
- ✅ The harness's fake speaker plays a player for a minute and ends it when
  `Headless::end_audio` says, and answers `pause`, `resume` and `seek` with
  the player's events; `Headless::audio_calls()` lists what the app asked of
  it. The flow tests already drive it: a speech clip and a song open and
  resume (`tests/flows.rs`), the Transcribe player pauses
  (`tests/parity_asr.rs`). None ends a clip with `end_audio`, and none can
  press a system's transport key until a handler is set.

**Handlers kept for the app's life would keep the media keys.** A platform
leaves its remote-command targets installed and enabled while the session
has a metadata, a state other than `None`, *or any handler* (`sync`, the
Apple `media_session.rs`). So they are set while a clip loads, plays or
stands paused, and cleared when nothing is at hand (idle, ended, failed).
Kept, an idle Studio would hold the keyboard's and the headset's play/pause,
and the player before it would not get them back.

**A defect to mend in the same change: a pause during a load is dropped.**
`pause()` acts only when a player is at hand. While `play()` still fetches an
`http(s)` clip there is none, so the pause the button shows while it loads
does nothing, and the clip plays when fetched. A browser pauses an element
that is still buffering. The system's pause would show the same nothing; a
pause with a load pending should cancel the load.

**The shape proposed.**

- One bridge in `audio/playback.rs`, started from `App` beside
  `start_player()`: an effect on `view()`'s id and state that publishes the
  clip's title and its state (loading and playing as `Playing`, paused as
  `Paused`, anything else as `None`, with the handlers cleared) and, while a
  clip is at hand, `Play` → `resume()`, `Pause` → `pause()`, `Stop` →
  `stop()`.
- A title: the player knows a clip by its id alone, so `play` takes a label
  with it — a song's `title`, a voice's name, the transcribed file's name, a
  take's name — and `Tensa Studio` where a page has none, which is all a
  browser shows.
- Tests, headless: a clip loading or playing is `Playing` under its title; a
  pause is `Paused`; the end and a stop are `None`; the system's `Play`,
  `Pause` and `Stop` ask the speaker `resume`, `pause` and `close`; a pause
  while a clip loads cancels the load; with nothing at hand a press asks
  nothing of the speaker.
- One look by hand, since it is the system's own UI and looking must not
  take the screen from the person at it: a song playing, the media key
  pauses it and Control Center names it; the Studio idle, the key goes to
  the player before it.

**For the local parity notes**, not the README: no artwork and no scrubber
(the API has neither); a finished clip is not left controllable, as a
browser's tab is until it closes; the Video page's clip is not in Now
Playing; the live TTS stream and Realtime are not, as on the web.

### 2. In by the upgrade

- `FileDialog`: the eight askers share three in the store (`ask_for_file`,
  `ask_for_files`, `ask_where_to_save`).
- Windows' spell-check as it types: off for the monospace and masked fields,
  the server address and the JSON schema.

### 3. Comes with 0.11; nothing to take

- **A select's popup grows to its widest item.** The web's 23 `<select>` in
  10 files are the browser's own menus, which do the same; 0.10 wrapped or
  cut them. Rust has `popup_class` to bring the trigger's width back (TSX's
  `popupClass="w-0"`); it is not wanted.
- Text selection stays while a button outside it is pressed. A double-click
  on Chinese or Japanese text selects a word by the system's segmenter.
  Windows' text, DPI, pen and UI Automation pass. The engine no longer
  collects while the user scrolls, and the release's CPU and memory figures.

### 4. Does not apply

| Capability | Why not |
| --- | --- |
| Gradient text (`backgroundClip: "text"`), variable fonts | The web Studio uses neither: no `bg-clip-text`, no `font-variation`. |
| Polygon clips | The web clips once, with `inset()`, on the SVG stage's split; the client does the same with `ClipInset`. |
| Shared elements | The web has no shared-element motion (no framer-motion); the client no `shared_element`. |
| `ShortcutInput` | No page of key bindings on either side. |
| `onTextInput` for a view of one's own | No canvas of the client's takes typing: the canvas draws icons and charts. |
| `Shader.frameRate`; the GPU device closing | No shader and no GPU view in the client. |
| Editor, DataTable, DiffView, RichEditor | Not used; the client draws its own fields. |
| Private windows | Nothing on a page must stay out of a screen share. |
| Helper programs (`assets` in `nsh.json`) | The client does not start the server; `tensa studio` finds and starts the client. |
| Launch links, `NSH_APP_DIR`, `nsh-extra`, `nsh-icon`, NavStack, Android, the terminal | No URL scheme, no such variable, no such crate, no navigator, no such platform in the client. |

### 5. Packaging, when the client is distributed

The `.nshpkg` payload is compressed with zstd (the Gallery: 8.40 → 2.04
MiB), `nsh update-manifest` writes a patch from the package installed to the
next, and an Icon Composer document can be the app icon. All on the
`nsh publish` path, which the client does not use: the README's `nsh package
--target macos` makes an `.app`, as before. `nsh vendor` and `--offline` are
not needed either: CI's `studio-native` job builds with Cargo and
`rust-cache`.

The README still named NSH 0.10 twice after the upgrade; it names 0.11.

## Decision

Take `MediaSession` for the shared clip player, in the shape above, with the
load-canceling pause. Leave the Video page's clip out until its element
reports a pause, and take nothing else.

## Closed since

Taken on 2026-12-26, in `6bffe82` and read again after: the bridge in
`audio/playback.rs`, the handlers let go with nothing at hand, a clip named
by its page, and a pause during a fetch, which now has the clip go on being
fetched and stand paused once it is at hand, as an element a browser is
still buffering does (the cancel first written is gone: it asked for the
file twice). The Video page's clip stays out, as under *Decision*.

## Risks

- That macOS hands an idle Studio the media keys was read from the
  platform's code, not seen; the look by hand settles it.
- A finished clip dropped from the session differs from a browser's tab,
  which stays controllable until it closes; noted for the parity notes.
- The publication is three lines of glue that the headless tests read only
  through the engine's own snapshot.
