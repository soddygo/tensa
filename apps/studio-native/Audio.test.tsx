import { open, test } from "nsh/test";
test("audio probe", async () => {
  const app = await open(".", { width: 1180, height: 760, network: "live" });
  await app.waitFor("live");
  await app.press("role:button[Speech]");
  await app.waitFor("text:Text");
  await app.type("text:Text", "probe one two three");
  await app.press("role:button[Generate]");
  await app.waitFor("text:Latest");
  for (const ms of [300, 1000, 2000, 4000]) {
    await app.wait(ms);
    const texts = app.texts().filter((t) => t.includes("loading") || t.includes("playing") || t.includes("0:0") || t.includes("failed"));
    console.log(`t+${ms}: ${JSON.stringify(texts)}`);
  }
});
