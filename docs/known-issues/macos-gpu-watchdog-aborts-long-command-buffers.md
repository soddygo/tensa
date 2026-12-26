# Known issue: the macOS GPU watchdog aborts long compute command buffers (`Impacting Interactivity`)

Status: Open · Owner: model runtimes (`models/*`, `crates/metal`), not the native
client · Date: 2026-12-23 · Reproduced: 3 / 3 on the machine below

## Summary

While the display is on and the user is active, macOS kills a Metal compute
command buffer that occupies the GPU for too long, to keep the interface
responsive. The command buffer fails with

```
Metal execution error: Impacting Interactivity (0000000e:kIOGPUCommandBufferCallbackErrorImpactingInteractivity)
```

and the kernel logs `AGX: Channel error 14` at the same millisecond. On this
machine a resident-model request is aborted about 3.7 s after it arrives, so
the watchdog's threshold is at or below that; the threshold itself was not
measured separately.

Two passes run long enough to trip it: the **Unlimited-SVG vision pass**
(reproduced here, every time) and the **Wan 2.2 FP8 VAE decode** (seen earlier
under the same conditions, not re-reproduced for this record).

This is a server-side GPU scheduling problem. The native client only shows
the server's error: the SVG page's phase becomes `Error`, and in the earlier
video run the job failed at its decode step. It is recorded here to be fixed
and proposed in its own change.

## Environment

| | |
| ---- | ---- |
| Machine | Apple M2 Max, 64 GiB |
| System | macOS 27.2.1 (26B131) |
| Metal tier selected by tensa | `metal3` (portable tier, no Metal 4 NAX fast paths) |
| tensa | 0.6.2, `1453229` on `feat/native-studio-dev` (debug build) |
| Model | `unlimited-svg`, precision `q8`, 3 907 MiB wired after load |
| Display | On since 08:09 that day, sleep prevented (`pmset -g assertions`) |

## Reproduction

With the server running and the display on, trace any image through the
streaming endpoint. The web Studio's own sample is enough (512 × 512):

```bash
python3 - <<'EOF'
import base64, json, pathlib
b64 = base64.b64encode(pathlib.Path("apps/studio/public/samples/alpine-sunset.jpg").read_bytes()).decode()
pathlib.Path("/tmp/svg-body.json").write_text(json.dumps({
    "imageBase64": "data:image/jpeg;base64," + b64,
    "filename": "alpine-sunset.jpg",
    "temperature": 0.2, "maxTokens": 256, "topP": 0.95, "stopOnSvgClose": True,
}))
EOF
curl -sN --max-time 120 -X POST http://127.0.0.1:8420/v1/svg/trace/stream \
  -H 'Content-Type: application/json' --data-binary @/tmp/svg-body.json
```

The answer is two events, then the stream ends:

```
event: status
data: {"stage":"loading","message":"Loading unlimited-svg..."}

event: error
data: {"error":"Metal execution error: Impacting Interactivity (0000000e:kIOGPUCommandBufferCallbackErrorImpactingInteractivity)"}
```

Three runs on the same day:

| Run | Model | Request to abort |
| ---- | ---- | ---- |
| 1 (17:45:03) | cold: loaded in 3.87 s | 7.68 s, of which 3.81 s after the engine was ready |
| 2 (17:46:32) | resident | 3.66 s |
| 3 (17:46:36) | resident | 3.78 s |

The vision pass is all that runs between the engine being ready and the
abort, and a resident-model request takes under 3.8 s in all, so the
threshold is below that: one command buffer is killed in under 3.8 s.

The watchdog only acts while the system is interactive (Metal's report says
`SystemIsUserInteractive = 1`). The display-off control was not repeated for
this record, because it means putting the user's screen to sleep: earlier on
this machine, with the display asleep, the same request completed.

The request leaves `unlimited-svg` resident (about 5 GiB). To free it:

```bash
curl -s -X POST http://127.0.0.1:8420/v1/runtime/models/unload \
  -H 'Content-Type: application/json' -d '{"modelId":"unlimited-svg"}'
```

## Evidence

The server's log (`tensa serve`) shows the load finishing, then nothing until
the client's error; the error itself goes only to the stream:

```
09:45:03.374Z INFO unlimited_svg_metal_runtime::context: initialized shared Metal AOT runtime for Unlimited-SVG device=Apple M2 Max tier=Metal3 metallib_kb=277
09:45:04.141Z INFO tensa_core::weights: indexed safetensors checkpoint for direct-pread device upload source=…/model-00001-of-00001.safetensors shards=1 tensors=2710
09:45:04.141Z INFO unlimited_svg::engine: loading Unlimited-SVG weights into native Metal 4 tensors=2710 precision="q8"
09:45:07.241Z INFO tensa_metal::context: committed native Metal MTLResidencySet to command queue buffers=758 wired_mib=3907
09:45:07.242Z INFO unlimited_svg::engine: SvgEngine ready device="Apple M2 Max" load_ms="3867.4" residency_mib=3907 prompt_len=1060
09:45:07.242Z INFO tensa_server::svg: Unlimited-SVG engine loaded on shared MetalContext model_id=unlimited-svg precision="q8" memory_mib=4986 load_ms="3867.4"
```

The system log has the decision itself, in the same millisecond (UTC+8 here;
the server logs in UTC):

```
17:45:11.054 E  kernel[0:831]   (AGXG14X) AGX: Channel error 14
17:45:11.055 E  tensa[2135:5b7bee9] (IOGPU) IOGPUMetalError: <private>
17:45:11.055 E  tensa[2135:5b7bee9] (Metal) Execution of the command buffer was aborted due to an error during execution. Impacting Interactivity (0000000e:kIOGPUCommandBufferCallbackErrorImpactingInteractivity)
        SystemIsUserInteractive = 1;
```

Runs 2 and 3 repeat the three lines at 17:46:36.44 and 17:46:40.23. To read
them, call the binary by path: in `zsh` the builtin `log` shadows
`/usr/bin/log`, and a bare `log show` prints nothing.

```bash
/usr/bin/log show --start '2026-12-23 17:45:00' --end '2026-12-23 17:45:15' --style compact \
  | grep -E 'AGX: Channel error|IOGPUMetalError|Impacting Interactivity'
```

## Root cause

One GPU serves both the system's display compositor and tensa's compute. While
the user is interactive the driver preempts compute to keep frames coming, and
it aborts a command buffer that holds the GPU past a threshold. The error code
is the driver's: `0x0e`, `kIOGPUCommandBufferCallbackErrorImpactingInteractivity`.
The abort comes from the kernel (`AGX: Channel error 14`), not from tensa.

Which command buffer: the vision pass in
`models/unlimited-svg/crates/unlimited-svg/src/vision.rs`,
`DeepEncoder::encode_stages_with_arena`, is submitted in four phases, each
ending in `batch.commit_and_wait()`:

| Phase | Work | Command buffers |
| ---- | ---- | ---- |
| 1 (line 447) | SAM patch embed + position embed | 1 |
| 2 (line 471) | the 12 SAM-ViT-B blocks, each over 19 600 window tokens, four of them with global attention over 16 384 | **2**, `self.sam_blocks.chunks(6)` (line 472) |
| 3 (line 645) | SAM neck and projector GEMMs | 1 |
| 4 (line 770) | CLIP-L-14, 24 layers, 1 025 tokens | 1 |

Phase 2 puts six transformer blocks into one command buffer
(line 473 `ctx.begin_unretained_batch()`, encoding six blocks back to back,
line 642 `batch.commit_and_wait()`). On this machine that buffer alone passes
the watchdog's threshold; phases 1, 3 and 4 are short. The batching was
introduced for throughput in `1aa3767` (perf(unlimited-svg): 3.1x-3.7x faster
via NAX/…, #45, which wrote lines 471–473). How long the same buffer takes on
a Metal 4 machine was not measured here.

From reading the loop, the six blocks share a command buffer for speed only:
each chains to the next through scratch buffers in the arena, and nothing in
it needs them in one submission. The output comparison in the acceptance
criteria guards that reading.

## Scope

- **Unlimited-SVG vision pass**: reproduced above.
- **Wan 2.2 FP8 VAE decode**: the same error was seen earlier on this machine,
  with the display on, during the decode step of a `wan-2.2-fp8` generation.
  That run's log was overwritten when the server restarted, so it is not
  re-verified here. The decoder commits one command buffer per block
  (`models/wan/crates/vae/src/lib.rs`), so the same fix applies once the long
  one is identified: reproduce with a 720p generation and read the kernel's
  log line against the engine's progress.
- Anything else that keeps one command buffer on the GPU for seconds on this
  tier has the same exposure. No other pass has failed this way so far.

## Fix

Recommended: bound the work per command buffer rather than make it faster.

1. In `vision.rs`, submit Phase 2 with one or two blocks per command buffer
   (`chunks(6)` → `chunks(1)` or `chunks(2)`). One block is then the most a
   buffer holds; measure the longest (one with global attention) against the
   threshold to confirm, since blocks differ in weight. The extra
   `commit_and_wait()` per block costs one GPU–CPU sync each, negligible
   beside seconds of compute. Check phases 3 and 4 with the same measurement
   before assuming they are safe at larger image sizes.
2. In the Wan VAE decoder, find the long batch the same way and split it along
   its natural axis (frames or tiles).
3. Consider a single place that says how much work a command buffer may hold
   per Metal tier, so a new model does not reintroduce this.

An alternative is to make these passes faster on `metal3`, which is worth
more work than it saves here: it only moves the threshold.

## Acceptance criteria for the fix

- On the machine above, display on, the reproduction succeeds 3 times out of 3
  and `/usr/bin/log` shows no `AGX: Channel error 14` in those windows.
- A Wan 2.2 FP8 generation at 720p completes with the display on.
- The vision stages' outputs are unchanged. The crates have no GPU
  conformance test (only `preprocess`, `svg` and `bicubic` unit tests), so
  compare directly: with the display asleep the unsplit pass completes on
  this machine, so record `encode_stages`' outputs for the sample image
  before and after the change and compare them bit for bit, and check a
  traced SVG at temperature 0 with a fixed seed is byte-identical.
- On a Metal 4 machine the vision pass is no slower by more than run-to-run
  noise; record both timings in the change.

## Workarounds until then

- Run the trace or the generation with the display asleep.
- Run on hardware where tensa selects the Metal 4 tier, which is where the
  NAX fast paths apply (`GpuProfile::from_device_caps` in
  `crates/metal/src/context.rs`: Apple GPU family 10, M5 and later). Whether
  the fast paths alone keep the buffer under the threshold was not measured;
  M2, M3 and M4 all take the `metal3` tier.
