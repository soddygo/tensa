// The Rust root on the real macOS host (`nsh test --target macos`), with a
// `tensa serve` (or a stand-in) on 127.0.0.1:8420 (or `TENSA_SERVER_URL`):
// screenshots of the shell with a streamed reply, the settings, the Runtime
// page, the Speech page with a generated clip, the Transcribe, Music, Video,
// SVG and Kids pages, in light and dark. Not run by `make studio-native-test`:
// it needs the `nsh` CLI and the server.
import { expect, open, test } from "nsh/test";

test("the pages on macOS", async () => {
  const app = await open(".", { width: 1180, height: 760, network: "live" });
  await app.waitFor("live");
  await app.type("text:Message the model…", "Explain Rust's borrow checker in three bullets.");
  await app.press("role:button[Send]");
  await app.waitFor("role:button[Stop]");
  await app.waitFor("role:button[Send]", { timeout: 60_000 });
  await app.waitUntil(() => app.texts().some((t) => t.includes("end_turn")));
  await app.screenshot("target/chat-light.png");
  await app.press("label:Settings");
  await app.waitFor("label:Max tokens");
  await app.screenshot("target/settings-light.png");
  await app.press("role:button[Cancel]");
  await app.waitFor("role:button[Cancel]", { state: "gone" });
  await app.press("role:button[Runtime]");
  await app.waitFor("Unload all");
  await app.screenshot("target/runtime-light.png");
  await app.press("role:button[Speech]");
  await app.waitFor("text:Text");
  await app.type("text:Text", "Welcome to Tensa Studio. Every model runs on this machine.");
  await app.press("role:button[Generate]");
  await app.waitFor("text:Welcome to Tensa Studio. Every model runs on this machine.", { timeout: 60_000 });
  await app.waitUntil(() => app.texts().some((t) => t.includes("playing")), { timeout: 20_000 });
  await app.screenshot("target/speech-light.png");
  await app.press("role:button[ASR]");
  await app.waitFor("role:button[Record]");
  await app.screenshot("target/asr-light.png");
  await app.press("role:button[Music]");
  await app.waitFor("text:Make music");
  await app.waitFor("text:Lo-fi Chill", { timeout: 20_000 }).catch(() => {});
  await app.type("text:What it is about", "Rainy lofi to study to, soft piano and mellow drums.");
  await app.press("role:button[Generate]");
  await app.waitFor("role:button[Save to library]", { timeout: 60_000 });
  await app.screenshot("target/music-light.png");
  await app.press("role:button[Video]");
  await app.waitFor("text:Make a video");
  await app.type("text:What it shows", "A little bear walking on a sunny beach at dusk.");
  await app.press("role:button[Generate]");
  await app.waitFor("label:Save the clip as a file", { timeout: 60_000 });
  await app.wait(600);
  await app.screenshot("target/video-light.png");
  await app.press("role:button[SVG]");
  await app.waitFor("text:Trace to SVG");
  await app.screenshot("target/svg-light.png");
  await app.press("role:button[Kids]");
  await app.waitFor("text:Make a kids' episode");
  await app.type("text:What it is about", "A sleepy little bear counting stars before bed");
  await app.press("role:button[Write storyboard]");
  await app.waitFor("text:Little Bear's Starry Night", { timeout: 60_000 });
  await app.screenshot("target/kids-light.png");
  await app.press("role:button[Render episode]");
  await app.waitFor("role:button[Save]", { timeout: 60_000 });
  await app.wait(600);
  await app.screenshot("target/kids-rendered-light.png");
  await app.setColorScheme("dark");
  await app.wait(500);
  await app.screenshot("target/kids-dark.png");
  await app.press("role:button[Music]");
  await app.waitFor("text:Make music");
  await app.screenshot("target/music-dark.png");
  await app.press("role:button[ASR]");
  await app.waitFor("role:button[Record]");
  await app.screenshot("target/asr-dark.png");
  await app.press("role:button[Speech]");
  await app.waitFor("text:Text");
  await app.screenshot("target/speech-dark.png");
  await app.press("role:button[Runtime]");
  await app.waitFor("Unload all");
  await app.screenshot("target/runtime-dark.png");
  await app.press("role:button[Chat]");
  await app.waitFor("text:Message the model…");
  await app.screenshot("target/chat-dark.png");
  expect(app.texts()).toContain("Studio");
}, 240_000);
