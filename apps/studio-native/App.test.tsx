// The Rust root on the real macOS host (`nsh test --target macos`), with a
// `tensa serve` (or a stand-in) on 127.0.0.1:8420 (or `TENSA_SERVER_URL`):
// screenshots of the shell with a streamed reply, the settings, the Runtime
// page, the Speech page with a generated clip and the Transcribe page, in
// light and dark. Not run by `make studio-native-test`: it needs the `nsh`
// CLI and the server.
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
  await app.setColorScheme("dark");
  await app.wait(500);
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
}, 150_000);
