import { expect, open, test } from "nsh/test";

const UNAVAILABLE = "ERR_MEDIA_VIEWER_NOT_AVAILABLE";

test(
  "the system viewer answers on this platform",
  async () => {
    const app = await open("../App.tsx");
    const text = (id: string) => app.texts(`id:${id}`)[0] ?? "";
    await app.waitUntil(() => text("status") === "ready", { timeout: 120000 });
    const os = text("os");
    const web = os === "web";
    const apple = os === "ios" || os === "macos";
    const shown = os === "linux" || os === "windows" ? "opened" : "closed";
    const wrong: string[] = [];

    async function check(name: string, want: string): Promise<void> {
      const settled = () => text("status").startsWith(`${name} `) && text("status") !== `${name} showing`;
      try {
        await app.press(`id:${name}`);
        await app.waitUntil(settled, { timeout: 60000 });
      } catch (error) {
        wrong.push(`${name}: ${String(error)}`);
        return;
      }
      const got = text("status").slice(name.length + 1);
      if (got !== want) wrong.push(`${name}: got ${got}, want ${want}, saw ${text("seen")}`);
    }

    await check("available", "true");
    await check("missing", web ? UNAVAILABLE : "ERR_MEDIA_VIEWER_FILE_NOT_FOUND");
    await check("outside", web ? UNAVAILABLE : "ERR_MEDIA_VIEWER_ACCESS_DENIED");
    await check("text", web ? UNAVAILABLE : shown);
    if (apple && text("seen") === "nothing") wrong.push("text: no viewer was on screen");
    await check("pictures", web ? UNAVAILABLE : shown);
    if (!apple && !web) await check("unhandled", "ERR_MEDIA_VIEWER_NO_APP");
    if (os === "ios") await check("video", "ERR_MEDIA_VIEWER_UNSUPPORTED_TYPE");
    await check("data", shown);
    if (web) {
      if (text("seen") !== "two.png (2 of 2) img") wrong.push(`data: saw ${text("seen")}`);
      await check("keys", "closed");
      if (text("seen") !== "two.png (2 of 2) img then one.png (1 of 2) img") wrong.push(`keys: saw ${text("seen")}`);
      await check("twice", "ERR_MEDIA_VIEWER_IN_PROGRESS then closed");
      await check("link", "closed");
      if (text("seen") !== "one.png (1 of 2) img [blob: one.png]") wrong.push(`link: saw ${text("seen")}`);
      await check("mixed", "closed");
      if (text("seen") !== "one.png (1 of 2) img then sheet.xlsx (2 of 2) p with blob: sheet.xlsx") {
        wrong.push(`mixed: saw ${text("seen")}`);
      }
      await check("unsupported", "ERR_MEDIA_VIEWER_NO_APP");
    }
    await check("rust", web ? UNAVAILABLE : shown);
    expect(wrong).toEqual([]);
  },
  600000,
);
