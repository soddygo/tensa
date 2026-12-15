// The Rust root on the real macOS host (`nsh test --target macos`), with a
// `tensa serve` on 127.0.0.1:8420: a screenshot of the shell, then of a reply
// streamed in from the real model, in light and dark. Not run by
// `make studio-native-test`: it needs the `nsh` CLI and the server.
import { expect, open, test } from "nsh/test";

test("the shell and a streamed reply on macOS", async () => {
  const app = await open(".", { width: 1180, height: 760 });
  await app.waitFor("live");
  await app.screenshot("target/shell-light.png");
  await app.type("text:Message the model…", "Explain Rust's borrow checker in three bullets.");
  await app.press("role:button[Send]");
  await app.waitFor("role:button[Stop]");
  // The first request may load the model first.
  await app.waitFor("role:button[Send]", { timeout: 170_000 });
  await app.screenshot("target/reply-light.png");
  await app.setColorScheme("dark");
  await app.wait(500);
  await app.screenshot("target/reply-dark.png");
  expect(app.texts()).toContain("Studio");
}, 200_000);
