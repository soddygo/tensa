# Known issue: an intermittent `invalid GPU kernel argument` fails a chat reply

Status: Open · Owner: model runtimes (`qwen4` engine, `crates/metal`), not the
native client · Date: 2026-12-23 · Reproduced: 1 time in 7 requests; not
reproduced on an immediate retry

## Summary

A chat reply on the resident `qwen4-35b-a3b` failed before its first token with

```
GPU backend error: invalid GPU kernel argument (MetalBuffer::as_mut_bytes): mutable host access requires owned Placement::Host buffer
```

The request was the third one in the model's session and the first of a new
conversation, about six minutes after the previous one; the two requests
before it and the retry right after it succeeded on the same loaded model
(the retry: `1176ms TTFT · 29.6 tok/s · 57 in (64% cached) / 143 out`). The
server logged nothing for it: the message is only what the client got in the
stream.

The check that fires is the metal crate's: the host asked to write a buffer
that was not created as an owned host-placement one. That points at a path
taken only sometimes on a new conversation (a fresh state's pages, or a
prefix-cache hand-off), not at the usual decode loop, which ran for hundreds
of tokens on either side of the failure.

The native client shows the server's message as the reply's error with
`Retry` beside it, which is all it can do; the retry worked. It is recorded
here to be found and fixed in its own change.

## Reproduction

Not deterministic. The closest recipe, from the native client:

1. Chat with `qwen4-35b-a3b` until the model is resident (two short replies).
2. Wait about six minutes without a request.
3. Start a new conversation and send a message.

Seven requests were made in that session; one failed this way. The display
was on, and `unlimited-svg` had been loaded and unloaded in between for the
SVG page.

## Environment

| | |
| ---- | ---- |
| Machine | Apple M2 Max, 64 GiB |
| System | macOS 27.2.1 (26B131) |
| Metal tier selected by tensa | `metal3` |
| tensa | 0.6.2, `ee2cb5b` on `feat/native-studio-dev` (debug build), served with `--data-dir` |
| Model | `qwen4-35b-a3b`, 29 816 MiB wired, `paged_kv_mode=PagedQ4Nvme` |
| Client | `tensa-studio-native` at `ee2cb5b`, protocol OpenAI Chat, state not persisted |

## What would settle it

- The server's log level for GPU errors: the failure left no line in the
  server's output or the unified log.
- A `RUST_BACKTRACE` at the check in `MetalBuffer::as_mut_bytes`, to name the
  caller (the paged KV path is the first suspect).
