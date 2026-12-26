# Survey: how to find and close what the browser gives the web Studio by itself

Status: Done · Owner: studio-native · Date: 2026-12-25 · Outcome: **A METHOD IN FIVE STEPS, AND SIX MORE GAPS FOUND WITH IT ON THE FIRST PASS**

## Question

The MediaSession survey
([`survey-nsh-0.11-capabilities-for-studio-native.md`](survey-nsh-0.11-capabilities-for-studio-native.md))
found a parity gap nobody had looked for: the web Studio has the system's
media controls because its clips are `<audio>` elements and a browser does
that by itself; the client has none. No line of the web's source says so, so
the page-by-page, control-by-control comparison could not see it. **What is
a good way to find and close gaps of this kind — behavior the web Studio has
from its platform and not from its code?**

## Method

- **The partition.** What the web's source listens to, read mechanically:
  every React `on*=` prop and every `addEventListener` in `apps/studio/src`.
  What it listens to is its own behavior; the rest of what a user can do to
  the page is the platform's.
- **The walk, both ways.** For each verb the source never listens to, what a
  browser does (the HTML Standard's clauses on what a user agent may provide,
  Chrome's documentation, MDN) and what nsh 0.11.0 and the client do (the
  crates the client pins, read from crates.io; the client's source; one probe
  on the running app, in the background). Then for each kind of element the
  client uses, what nsh does by default and whether the user of its HTML
  counterpart ever sees it.
- **The precedent.** How others draw the same line: the checklists that make
  a web view feel native (the same list, the opposite goal), cross-platform
  parity testing, and nsh's own stand on who carries a default.

```text
what the user can do to the web Studio
│
├── the source listens for it ──▶ the app's own behavior
│                               (16 DOM `on*` props, 9 `addEventListener` targets)
│                               ▶ seen: the pages laid out control by control
│
└── the source never listens  ──▶ the platform's behavior
    (contextmenu, dragstart, copy, cut, select, hover, …)   ◀ not seen there
      │
      ▼  the walk: by verb, the browser pinned, nsh and the client read or probed
      │
      ├── L0  nsh does the same by default         ──▶ verify, record
      ├── L1  nsh can; its default differs         ──▶ set once, in the shared wrappers
      ├── L2  nsh has the API; nothing wires it    ──▶ one bridge at the shared choke point
      ├── L3  nsh cannot; an app cannot build it   ──▶ ask upstream
      └── L4  not wanted                           ──▶ record, with the reason
```

## Findings

### 1. The partition is mechanical, and most of the platform's part is invisible otherwise

The web Studio listens to 16 DOM event props (`onClick` ×252, `onChange`
×146, `onKeyDown` ×7, `onDrop`, `onDragOver`, `onDragLeave`, `onPaste`,
`onPlay`, `onPause`, `onEnded`, `onTimeUpdate`, `onLoadedMetadata`, `onLoad`,
`onError`, `onSubmit`, `onBlur`) and 9 DOM `addEventListener` targets
(`keydown`, `paste`, `mousedown`, `message`, `load`, `error`, `beforeunload`,
`unhandledrejection`, `DOMContentLoaded`). It never listens to `contextmenu`,
`dragstart`, `copy`, `cut`, `select`, `invalid`, a scroll, a wheel, or any
pointer move or hover. Each of those is something the browser does for the
page, with no code on the other side to compare against.

### 2. The first pass: what the walk finds today

| Verb | On the web | In the client today | Verdict |
| --- | --- | --- | --- |
| Press a media key; read Now Playing | The browser, for every `<audio>` / `<video>` (`WaveformPlayer.tsx`, the workbenches' clip lists, `MusicPage.tsx:1142`, `VideoPage.tsx:993`) | Nothing. Clips go through one `AudioPlayer` (`audio/playback.rs`); the Video stage through `video()` (`pages/video.rs:1205`) | **L2** for the clips: the other memo's bridge. **L3** for the stage: `Video` reports load, progress, end, buffer and error, not a pause made with its own controls |
| A clip's speed, download, cast, picture in picture, fullscreen | Chrome adds them to `controls` (download, fullscreen and remote playback since 58; the speed control since 2021); the web sets no `controlsList` | A custom player: play, seek, time (`ui/playback.rs`), no speed; a save dialog | Record, once the browser is pinned |
| Select and copy any text | Everywhere but 5 `select-none` lines in 2 files | Only where opted in: `nsh-core` `text.rs:837-840` makes a text selectable when `selectable == Some(true)`; the client opts in at 4 places (`ui/web.rs:60,71`, `pages/chat.rs:1972,2737`) | **L1**: selectable at the root, off where the web's 5 lines are |
| Typing aids | An underline; never a correction, a smart quote or a dash (one `spellCheck={false}`, `SettingsDrawer.tsx:340`) | One switch, on by default (`nsh-core` `element/host.rs:821-824`): on macOS it sets spell checking, automatic correction, smart quotes, dashes and text replacement to the system's settings (`nsh-platform-macos` `text_input.rs:4688-4704`). The client turns it off for its mono, masked and key fields (in the wrappers and at three call sites) and leaves it on for the prose ones. Probe on the running app: a doubled hyphen, a quoted word and a misspelt word typed into the chat prompt came out as typed | **L1**: off everywhere, as typed. **L3**: ask for the switch to be split |
| Type Chinese, dictate, pick an emoji; undo | The system's input method, in a browser | The same, in an `NSTextView` (`setMarkedText`, `insertText`, `unmarkText` in `text_input.rs`); undo in the core's `text_edit.rs`. No test composes | **L0**; a composing test would pin it |
| Tab, Return, Space, Escape | The browser | nsh's keymap: Return and Space press the focused control, then the menu's shortcuts, Escape and Tab (`nsh-testing` `headless/keyboard.rs:69-94`); the client's tests press buttons so | **L0** |
| Find in the page, zoom the page (⌘F, ⌘±) | The browser's own UI | No such shortcut: the shell binds `mod+enter` (`shell.rs:39`), pages their own | **L4**, with the reason |
| Right-click a reply, a link, an image | The browser's menu: Copy, Look Up, Open in a new tab, Save image as | A field has AppKit's menu (it is an `NSTextView`). Elsewhere nothing: nsh routes `EventKind::ContextMenu` to handlers (`nsh-core` `core/components.rs:8092-8100`) and the client sets none | **L2** |
| Drag an image, a text or a link out | The browser: an `img`, a text and a link drag by default | Not possible: nsh 0.11.0 drags within an app (`nsh-core` `core/drag.rs:260,288`) and takes dropped files; no platform starts a drag to another app (no `beginDraggingSession` in the Apple crates) | **L3** upstream; record |
| Drop a file on a page | `onDrop` on the SVG and Transcribe pages | `on_file_drop` on the same two (`pages/svg.rs:39`, `pages/asr.rs:34`) | **L0** |
| Save a clip, a drawing, a transcript | The browser downloads: nine `download` anchors in seven files; Chrome saves to Downloads without asking | A save dialog, seven askers (`ask_where_to_save`) | Record; not in the parity notes today |
| A tooltip | `title=` ×71 in 15 files | Its own, on the pointer's rest | **L0**, recorded |
| The window's title; a notification | A static title, no notification (`document.title` and `Notification` appear nowhere in the web) | The same | **L0** |

Six rows are gaps the client did not know it had: media keys for the clips
and for the Video stage, selectable text, typing aids, the context menu and
the drag out. Three more are differences to record: the clip controls the
browser adds, where a download goes, and ⌘F with zoom.

### 3. Who carries a default: nsh does not carry the browser's

- MediaSession is an opt-in module of play, pause and stop, with artwork,
  seeking and tracks left out on purpose
  ([#6316](https://github.com/longbridge/nsh/issues/6316), closed by
  [#6346](https://github.com/longbridge/nsh/pull/6346)).
- An `<Audio>` element beside `<Video>` was declined within the hour: "An
  app can build this itself with `AudioPlayer` plus `View` / `Text` today"
  ([#6387](https://github.com/longbridge/nsh/issues/6387), not planned).

So a browser-like default belongs to the client, and **L3 is only for what an
app cannot build itself**: `Video` reporting its own pause, a drag to another
app, the typing switch split.

### 4. The reference has to be pinned to one browser

The controls a browser adds, where a download goes and how a select opens
differ between browsers (MDN: the native controls "are different in each
browser"). The partition does not depend on the browser; the expected
behavior does.

### 5. Prior art, and what to take from it

- **The same list, the opposite goal.** The checklists that make a web view
  feel native ([`yetone/native-feel-skill`](https://github.com/yetone/native-feel-skill),
  [`agmmnn/desktop-feel`](https://github.com/agmmnn/desktop-feel)) enumerate
  the platform's verbs by their "tells": the context menu, selection on
  labels, the drag ghost, keyboard navigation and focus rings, input methods
  ("test with Pinyin specifically"), spelling underlines, a download bar
  against a save panel. They confirm the catalog; the client walks it keeping
  what the web keeps.
- **Parity by shared journeys.** Cross-platform suites "share the journey and
  the IDs, keep the specs separate"
  ([DevXTools, 2026-11-29](https://devxtools.dev/guides/react-native-e2e-maestro-playwright));
  [TestChimp, 2026-06-04](https://docs.testchimp.io/blog/multi-platform-test-automation-web-mobile):
  share Arrange, not Act and Assert;
  [still-point #81, 2026-04-01](https://github.com/auerbachb/still-point/issues/81)
  keeps test vectors both suites read. Good for flows; silent on the system's
  own UI.
- **A stated parity requirement.** [Android's desktop quality
  guidelines](http://developer.android.com/docs/quality-guidelines/adaptive-app-quality/experiences/desktop)
  require "keyboard shortcut parity with equivalent web and desktop versions
  of the app whenever possible".
- **The standard itself.** The [HTML
  Standard](https://html.spec.whatwg.org/multipage/media.html) says a user
  agent may expose media controls "in the media element's context menu,
  platform media keys, or a remote interface": platform behavior is
  specified, so the catalog has an authoritative source.

## Decision

**Take the walk as the way these gaps are found, and close them at the
cheapest layer.**

1. **Pin the reference**: the web Studio in the browser the comparisons are
   made in, with its default settings (to name; a Chromium browser is assumed
   above).
2. **Walk by verb, both ways**: a verb of the browser the client lacks, and
   a default of nsh the web never shows (the typing aids are of the second
   kind). The partition seeds it; the table above is the start.
3. **Close at the cheapest layer**, each row naming what carries it: a
   wrapper, a bridge, an upstream issue or a recorded reason.
4. **Guard**: a headless test for every L1 and L2 row (the harness presses
   keys, composes, reads the clipboard and the selection, and makes the calls
   a platform makes); the accepted differences in the local parity notes.
   For what a page can show of a row (which texts are selectable, which
   controls are tab stops), the web can be asked by a browser automation, and
   its answer asserted on the client.
5. **At every nsh upgrade**, read "New for app authors" (a capability the
   client may now take) and "Breaking changes" (a default moved: read the
   table again). That is how MediaSession was found.

The first closures, in order: **L1**, text selectable at the root and no
typed-text corrections anywhere (both in the shared wrappers; the raw
`input()` call sites go through them); **L2**, the other memo's MediaSession
bridge and context menus on text, links and images; **L3**, three asks
upstream; **record**, where a download goes, the clip controls the browser
adds, and ⌘F with zoom.

## Closed since

On 2026-12-26, on the client, with a headless test for each: selectable text
at the root and a field that keeps what was typed (`ce5125b`); the media
controls told of the clip at hand, and a pause during a fetch that has the
clip stand paused once at hand (`6bffe82`); an image's menu, Copy Image and
Save Image As…, on a chat's attachments and the Decide page (`65911f8`) — a
link's menu was NSH's text view's own already. Each was then seen on the
desktop too: a drag selects a reply and the system's menu copies it, a
link's menu copies its URL, an image's copies the image and asks where to
save it, and Control Center names the song and pauses and plays it. A Linux job runs the client's gates in CI, failing
softly until its first green run. Still open: the drag out and the Video
stage's media keys (asked upstream), the spelling underline (asked), and the
three differences to record.

## Risks

- The first pass reads and greps; it does not run the web Studio in a
  browser. Rows read "by source" may differ in the running page, most of all
  the controls Chrome adds.
- The typing-aids probe sent synthesized keys to a window in the background,
  under one input source (Doubao Pinyin, the system's settings untouched):
  as typed there, not necessarily on every machine. By its code the switch
  follows the system's settings and the input source.
- A walk finds what its catalog names. A verb outside it — a gesture, a
  service menu, a preference a browser alone honors — needs a report to be
  found.
