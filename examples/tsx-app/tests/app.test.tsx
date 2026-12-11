import { open, test } from "nsh/test";

test("the memory backend shows a photo and reports the result", async () => {
  const app = await open("../App.tsx", { clock: {} });
  await app.waitFor("text:nsh-media-viewer");
  await app.press("id:show");
  await app.waitFor("text:show closed");
});
