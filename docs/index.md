# Docs

Documentation for Tensa: user-facing guides under [`guides/`](guides/), the multi-page GitHub Pages site (`index.html`, `inference.html`, `training.html`, `api.html`), and research memos under [`research/`](research/).

## Guides

| Guide | Topic |
| ----- | ----- |
| [`guides/inference.md`](guides/inference.md) | 11 multimodal model families, CLI, OpenAI/Anthropic/Realtime/Decide HTTP & WebSocket APIs, Studio UI |
| [`guides/training.md`](guides/training.md) | Zero-PyTorch native GPU training (`sft`, `dpo`, `grpo`, `router`, `cartridge`, Strands Decider, `/v1/train/sessions/*`) |
| [`guides/benchmarks.md`](guides/benchmarks.md) | Hardware inference cohorts & zero-PyTorch training parity benchmarks (Apple Metal & NVIDIA CUDA) |
| [`guides/architecture.md`](guides/architecture.md) | Design pillars, workspace layout, crate dependencies, publish order, and building from source (macOS / Linux CUDA) |

## Known issues

| Issue | Symptom | Status |
| ----- | ------- | ------ |
| [`known-issues/macos-gpu-watchdog-aborts-long-command-buffers.md`](known-issues/macos-gpu-watchdog-aborts-long-command-buffers.md) | With the display on, macOS aborts a Metal command buffer that holds the GPU too long (`Impacting Interactivity`): every Unlimited-SVG trace fails on an M2 Max, and a Wan 2.2 FP8 decode did | Open: split the long command buffers, in its own change; not a native client defect |
| [`known-issues/intermittent-invalid-gpu-kernel-argument-in-chat.md`](known-issues/intermittent-invalid-gpu-kernel-argument-in-chat.md) | A chat reply on the resident `qwen4-35b-a3b` fails before its first token with `GPU backend error: invalid GPU kernel argument (MetalBuffer::as_mut_bytes)`, once in seven requests; the retry at once succeeds | Open: 1 of 7, not deterministic; name the caller of the check, in its own change; not a native client defect |
| [`known-issues/cohere-asr-timestamps-scratch-arena-overflow.md`](known-issues/cohere-asr-timestamps-scratch-arena-overflow.md) | A transcription with word timestamps fails with `ScratchArena overflow: cursor=98994944 req=3134464 capacity=100663296` as soon as the audio is split into chunks (over about 35 s); the same audio transcribes without timestamps | Resolved in v0.8.0 (`c9eff41`): the arena is sized from the model's config; verified at 41 s and 123 s with timestamps |
| [`known-issues/voxcpm-streaming-slower-than-real-time-on-m2-max.md`](known-issues/voxcpm-streaming-slower-than-real-time-on-m2-max.md) | `VoxCPM2` streamed at the Studio's defaults (15 steps, CFG 2.0) makes audio at 0.73× real time on an M2 Max, GPU-bound (0.56× on a debug build; 10 steps keep up), so the web Studio's "Speak Now (Live Stream)" runs dry after every piece | Open (unchanged on v0.8.0): choose the streaming default's steps by the GPU, or make a step cheaper; the native client plays as the web does; not a native client defect |
| [`known-issues/macos-build-needs-xcode-for-metal-shaders.md`](known-issues/macos-build-needs-xcode-for-metal-shaders.md) | A build from source on a Mac whose `xcode-select` points at the Command Line Tools stops with `xcrun: error: unable to find utility "metal"`: the Metal shaders are compiled at build time, and only Xcode has `metal` | Open: build with `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`, `xcode-select -s` Xcode, or `TENSA_METAL_BIN` naming Xcode's `metal`; `crates/metal-build` could look for Xcode itself |

## Research

| Memo | Question | Outcome |
| ---- | -------- | ------- |
| [`research/spike-run-js-ts-code-blocks-natively.md`](research/spike-run-js-ts-code-blocks-natively.md) | How does a JS/TS code block run locally in the NSH client, where the web uses a browser Worker and `sucrase`? | GO-with-amendments: hidden NSH `web_view` + `ElementRef::evaluate` (JavaScriptCore worker), TypeScript stripped in-process by oxc 0.163 |
| [`research/survey-nsh-0.11-capabilities-for-studio-native.md`](research/survey-nsh-0.11-capabilities-for-studio-native.md) | Which of NSH 0.11's new capabilities is the native Studio worth taking, with the web Studio as the parity standard? | ONE-TO-TAKE: `MediaSession` for the clip player, since the browser gives the web Studio's `<audio>` clips the system's controls and the client's have none; the rest is in by the upgrade, comes with it, or does not apply |
| [`research/survey-web-platform-defaults-parity.md`](research/survey-web-platform-defaults-parity.md) | How are the gaps found and closed that come from what a browser does for the web Studio by itself, which a control-by-control comparison cannot see? | A walk by verb, both ways, seeded by the events the web's source never listens to, each closed at the cheapest layer (nsh's default, a shared wrapper, one bridge, upstream, recorded); the first pass finds six more gaps (media keys on the Video stage, selectable text, typing aids, the context menu, the drag out) and three differences to record |
