# Known issue: Cohere ASR with word timestamps fails on audio longer than about half a minute (scratch arena overflow)

Status: Resolved in v0.8.0 (`c9eff41`, "size Metal scratch arena from model config") ·
Owner: `models/cohere-asr` engine, not the native client · Date: 2026-12-24 ·
Reproduced: 5 / 5 with timestamps on, 0 / 4 with them off

## Summary

A transcription that asks for word timestamps — which the Studio's
Transcribe page always does — fails as soon as the audio is long enough to
be split into chunks (over about 35 seconds):

```
invalid buffer/tensor shape: AtomicScratchArena::alloc: ScratchArena overflow: cursor=98994944 req=3134464 capacity=100663296 bytes
```

(`code: asr_failed`, HTTP error from the server.) The same audio without
timestamps transcribes: 614 s of it in 66 s. The web Studio sends the same
request and gets the same error; the native client only shows the server's
message in its red line.

## Reproduction

Against the running server, with no client involved. The fixture is one
10.24 s speech clip repeated `n` times:

```sh
for n in 2 4 12 30 60; do
  curl -s -F "file=@long$n.wav" -F 'language=' -F 'timestamps=true' \
    http://127.0.0.1:8420/v1/audio/transcriptions | head -c 200; echo
done
```

| Audio | `timestamps=true` | no timestamps |
| ---- | ----------------- | ------------- |
| 20.5 s (one chunk) | OK, 23 words, 3 s | OK |
| 41 s (two chunks) | **overflow** | OK |
| 122 s | **overflow** (7 s in) | OK |
| 307 s | **overflow** (16 s in) | OK |
| 614 s | **overflow** (30 s in) | OK, 66 s |

Every failure has the same cursor and the same request: 98 994 944 bytes
already taken, 3 134 464 more wanted, of a 100 663 296-byte arena.

## Cause

The engine runs one command buffer per chunk out of a fixed scratch arena
(`ARENA_BYTES`, 96 MiB: `models/cohere-asr/crates/engine/src/model.rs`),
reset at each pass. The splitter (`crates/core/src/audio.rs`,
`max_audio_clip_s: 35.0`, `overlap_chunk_second: 5.0`) cuts long audio into
chunks of 30–35 s, and a chunk past about 30.7 s has its mel padded to
`MAX_MEL_FRAMES` (4096). At that size the encoder pass has used 99 MB by the
time it asks for the alignment logits — five buffers of
`4096 × 191 × 4 = 3 134 464` bytes, allocated only when timestamps are on
(`model.rs`, the `t0_len * c_align * 4` allocations) — and 99 + 5 × 3.1 MB
is more than the arena holds. The comment on `ARENA_BYTES` ("comfortably
covers … with zero allocations") predates those buffers, or was sized on a
shorter chunk: a whole file of up to 20 s fits in one smaller chunk, which
is why short clips work.

## What would fix it

- Size the arena from the constants: the sum of every per-chunk allocation
  at `MAX_MEL_FRAMES`, with the five alignment buffers included (128 MiB
  would do), or move the alignment logits into the pre-allocated caches
  next to `boundary_logits_f32`.
- A regression test in the engine: a 41 s clip with `timestamps: true`.

## Resolution

`c9eff41` sizes the scratch arena from the model's configuration instead of
the fixed 96 MiB. Verified on v0.8.0 with the same fixture and request
(`timestamps=true`), 2026-12-25:

| Audio | v0.8.0 with timestamps |
| ----- | ---------------------- |
| 20.5 s (one chunk) | OK, 23 words |
| 41 s (two chunks) | OK, 46 words, 1.1 s |
| 123 s | OK, 136 words, 3 s |

Each word now also carries a CTC `score`. The transcription is kept below
as it was when the issue was open.

## Environment

| | |
| ---- | ---- |
| Machine | Apple M2 Max, 64 GiB |
| System | macOS 27.2.1 (26B131) |
| Metal tier selected by tensa | `metal3` |
| tensa | 0.6.2, `af0205a` on `feat/native-studio-dev` (debug build), served with `--data-dir` |
| Model | `cohere-transcribe-nano`, 1.03 GiB resident |
