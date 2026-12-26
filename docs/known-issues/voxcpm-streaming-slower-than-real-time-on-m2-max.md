# Known issue: VoxCPM2 streaming makes audio slower than it plays on an M2 Max (0.73× real time at the default 15 steps)

Status: Open · Owner: `models/voxcpm` engine and the streaming default, not
the native client · Date: 2026-12-24 · Reproduced: 7 / 7 streams at the
default steps on the release build (0.68–0.75× real time), 4 / 4 on debug

## Summary

`POST /v1/audio/speech` with `stream: true` and the Studio's defaults
(`inferenceTimesteps: 15`, `cfgValue: 2.0`, CFG-Zero\* on) answers with
pieces of about 320 ms of audio every 440 ms. A player that plays each piece
as it arrives — the web Studio's `createStreamingPcmPlayer` — runs dry
after every piece, so "Speak Now (Live Stream)" stutters: a break each
half-second, for the whole clip. It is not the machine being busy, and not a
regression: the synthesis is bound by the GPU, and each of its steps costs
more than a fifteenth of real time on this GPU.

| Server build | Steady rate |
| ------------ | ----------- |
| debug, before the merge (`cc0d991`) | 0.56× |
| debug, after it (`bf88199`) | 0.56–0.57× |
| release, 0.6.2 and 0.8.0 | 0.72–0.75× |

While a stream ran, the GPU read 97–99% busy, the server's CPU under 1%.
With every other app closed the memory in use fell to 11% of 64 GiB, and the
rate did not move (0.74×).

## Reproduction

Against the running server, with no client involved. The text is long
enough to outlast the start-up (about a hundred characters).

```sh
python3 - <<'EOF'
import http.client, json, time
body = {"model": "voxcpm2-8bit", "input": "大家好，欢迎来到 Tensa Studio 本地语音工作台。今天我们直接在本地 GPU 上运行 VoxCPM2，"
       "实现 48 kHz 高清流式语音合成与零样本声音克隆。这是一段用来测量流式合成速度的文字，它会再说几句话。"
       "如果合成比播放慢，播放就会周期性地停下来等待。",
       "speed": 1.0, "inferenceTimesteps": 15, "cfgValue": 2.0, "streamChunkPatches": 2, "autoChunk": True,
       "chunkMaxUnits": 180, "useCfgZeroStar": True, "trimSilenceVad": True, "stream": True, "save": False}
conn = http.client.HTTPConnection("127.0.0.1", 8420, timeout=600)
t0 = time.perf_counter()
conn.request("POST", "/v1/audio/speech", body=json.dumps(body).encode(), headers={"content-type": "application/json"})
resp = conn.getresponse()
arrivals, audio = [], 0.0
while piece := resp.read(4096):
    arrivals.append((time.perf_counter() - t0, len(piece)))
    audio += len(piece) / 96000
# What came after the third piece, over the time it took: the steady rate.
first, last = arrivals[3][0], arrivals[-1][0]
after = sum(n for _, n in arrivals[3:]) / 96000
print(f"{audio:.1f} s of audio in {arrivals[-1][0]:.1f} s; steady rate {after / (last - first):.2f}x real time")
EOF
```

```
22.3 s of audio in 31.3 s; steady rate 0.73x real time
```

## Cause

`models/voxcpm/crates/core/src/model/voxcpm2.rs` generates a patch at a
time: four frames, 160 ms of audio (`patch_size` 4 at 25 frames a second).
For every patch it runs `inferenceTimesteps` Euler steps of the flow
(`metal_layers.rs`, `solve_euler_in_batch`), and with CFG each step is a
pass of the DiT for the conditioned branch and one for the unconditional —
with the defaults, thirty passes for 160 ms of audio. Two patches are
decoded into one piece (`streamChunkPatches` 2), 320 ms of audio, and a
piece took 440 ms on this GPU. The GPU is saturated throughout, so the rate
follows the number of passes and little else:

| Setting (release)                 | Steady rate | Audio       | Wall time   |
| --------------------------------- | ----------- | ----------- | ----------- |
| 15 steps, CFG 2.0 (the default)   | 0.73×       | 21.5 s      | 29.9 s      |
| 12 steps                          | 0.86–0.91×  | 25.4–26.6 s | 29.9–30.0 s |
| 11 steps                          | 0.97×       | 27.3 s      | 28.8 s      |
| 10 steps                          | 1.07×       | 23.0 s      | 21.8 s      |
| 8 steps                           | 1.30×       | 27.1 s      | 21.3 s      |
| 6 steps                           | 1.65×       | 27.9 s      | 17.2 s      |
| 15 steps, CFG 1.0, CFG-Zero\* on  | 0.73×       | 29.0 s      | 40.2 s      |
| 15 steps, CFG 1.0, CFG-Zero\* off | 1.02–1.05×  | 30.0–35.4 s | 29.0–35.0 s |
| 15 steps, `streamChunkPatches` 4  | 0.75×       | 26.0 s      | 35.7 s      |

- CFG 1.0 alone changes nothing: with CFG-Zero\* on the step still runs
  both branches (`metal_layers.rs`, `solve_euler_in_batch`). With CFG-Zero\*
  off and CFG 1.0 it runs one, and the same fifteen steps keep up with real
  time — at the price of no guidance.
- The length of a reading varies by itself at temperature 1.0: the same
  text at the same settings came out 21.5, 24.9, 25.2 and 25.8 s long, and a
  shorter mixed Chinese-English one 9.6–17.4 s over nine readings. Anything
  that has to know how long a clip will be while it streams does not know it
  to within a quarter.
- The debug build's 0.56× is the same arithmetic without optimisation; it
  is what a developer runs, and it is why the client stuttered worse on a
  debug server.

## What would fix it

- **The streaming default, by device**: the server knows the GPU
  (`/v1/runtime/status` names it and its tier); ten steps keep up with real
  time on this one where fifteen do not. A default chosen for streaming from
  the device's tier — in the server, so that the web Studio gets it too —
  would make "Speak Now" sound as it arrives here.
- **A cheaper step**: the cost is passes × steps. Fewer passes for the same
  steps (guidance distilled into one branch, or the unconditional branch
  evaluated on some steps only), or fewer steps for the same quality.
- **Said to the client**: a header or a trailer with the pace and the
  reckoned length would let a player size its buffer from a measure, not
  from the text.
- **In the player**: hold a slower-than-real-time stream back until what is
  buffered can play through, instead of draining after each piece. Tried in
  the native client and set aside, to keep it playing as the web does: with
  the length reckoned from the words, a 13–15 s clip at 15 steps was held
  once for 6–8 s and then played whole.

## Environment

| | |
| ---- | ---- |
| Machine | Apple M2 Max, 64 GiB |
| System | macOS 27.2.1 (26B131) |
| Metal tier selected by tensa | `metal3` |
| tensa | 0.6.2 (`a9cbdfb`) when first measured; 0.8.0 (`f1820a9`) on 2026-12-25, release build at 0.72–0.73×: unchanged |
| Model | `voxcpm2-8bit` (`mlx-community/VoxCPM2-8bit`), 3.1 GiB resident |
| Request | the Studio's defaults: `inferenceTimesteps` 15, `cfgValue` 2.0, `useCfgZeroStar` true, `streamChunkPatches` 2, `speed` 1.0 |
