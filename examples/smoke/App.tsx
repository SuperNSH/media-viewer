import { mkdir, writeFile } from "fs/promises";
import { mount, platform, signal, Text, View } from "nsh";
import { MediaViewer, ViewerError, type ViewerResult } from "nsh-media-viewer";
import { Probe } from "smoke-native";

const DIR = "${dataDir}/smoke";
const ONE = new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 8, 0, 0, 0, 8, 8, 2, 0, 0, 0, 75, 109, 41, 220, 0, 0, 0, 17, 73, 68, 65, 84, 120, 218, 99, 120, 22, 165, 129, 21, 49, 12, 45, 9, 0, 90, 85, 90, 1, 132, 57, 22, 8, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130]);
const TWO = new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 8, 0, 0, 0, 8, 8, 2, 0, 0, 0, 75, 109, 41, 220, 0, 0, 0, 17, 73, 68, 65, 84, 120, 218, 99, 208, 168, 120, 134, 21, 49, 12, 45, 9, 0, 233, 115, 97, 129, 173, 167, 205, 51, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130]);
const TEXT = new Uint8Array([104, 101, 108, 108, 111, 10]);
// why: Windows guards a user's choice for txt and png, so CI can give a handler only to a type such as md.
const DOCUMENT = platform.os === "windows" ? "md" : "txt";
const PICTURE = platform.os === "windows" ? "md" : "png";
const OUTSIDE = platform.os === "windows" ? "C:/Windows/notes.txt" : "/etc/notes.txt";
const WATCHED = platform.os === "ios" || platform.os === "macos" || platform.os === "web";

const viewer = new MediaViewer();
const status = signal("preparing");
const seen = signal("nothing");

async function prepare(): Promise<void> {
  if (platform.os === "macos") await Probe.front();
  if (platform.os !== "web") {
    await mkdir(DIR, { recursive: true });
    await writeFile(`${DIR}/notes.${DOCUMENT}`, TEXT);
    await writeFile(`${DIR}/one.${PICTURE}`, ONE);
    await writeFile(`${DIR}/two.${PICTURE}`, TWO);
    await writeFile(`${DIR}/sheet.xlsx`, TEXT);
    await writeFile(`${DIR}/clip.mkv`, TEXT);
  }
  status.set("ready");
}

function codeOf(error: unknown): string {
  return error instanceof ViewerError ? error.code : String(error);
}

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function watch(how: string, settled: () => boolean): Promise<void> {
  for (let look = 0; look < 200 && !settled(); look += 1) {
    const shown = await Probe.viewer();
    if (shown !== "") {
      seen.set(shown);
      await sleep(1500);
      if (how === "keys") {
        await Probe.dismiss("ArrowRight");
        seen.set(`${shown} then ${await Probe.viewer()}`);
        await Probe.dismiss("escape");
      } else if (how === "link") {
        seen.set(`${shown} [${await Probe.download()}]`);
        await Probe.dismiss("close");
      } else if (how === "step") {
        await Probe.dismiss("ArrowRight");
        seen.set(`${shown} then ${await Probe.viewer()} with ${await Probe.download()}`);
        await Probe.dismiss("escape");
      } else {
        await Probe.dismiss(how);
      }
      return;
    }
    await sleep(100);
  }
}

function run(name: string, start: () => Promise<string>, how = "close"): void {
  status.set(`${name} showing`);
  seen.set("nothing");
  let settled = false;
  void Promise.resolve()
    .then(start)
    .catch(codeOf)
    .then((text) => {
      settled = true;
      status.set(`${name} ${text}`);
    });
  if (WATCHED) void watch(how, () => settled);
}

function shown(result: Promise<ViewerResult>): Promise<string> {
  return result.then((answer) => answer.status);
}

function files(names: string[], index = 0): () => Promise<string> {
  return () => shown(viewer.show({ files: names.map((name) => `${DIR}/${name}`), index }));
}

function data(): Promise<string> {
  return shown(
    viewer.showData({
      files: [
        { name: `one.${PICTURE}`, data: ONE },
        { name: `two.${PICTURE}`, data: TWO },
      ],
      index: 1,
    }),
  );
}

function linkData(): Promise<string> {
  return shown(
    viewer.showData({
      files: [
        { name: `one.${PICTURE}`, data: ONE },
        { name: "notes.txt", data: TEXT },
      ],
    }),
  );
}

function mixedData(): Promise<string> {
  return shown(
    viewer.showData({
      files: [
        { name: `one.${PICTURE}`, data: ONE },
        { name: "sheet.xlsx", data: TEXT },
      ],
    }),
  );
}

function unsupportedData(): Promise<string> {
  return viewer.showData({ files: [{ name: "sheet.xlsx", data: TEXT }] }).then((answer) => answer.status, codeOf);
}

function twice(): Promise<string> {
  const first = data();
  return new MediaViewer()
    .showData({ files: [{ name: `one.${PICTURE}`, data: ONE }] })
    .then((answer) => answer.status, codeOf)
    .then(async (second) => `${second} then ${await first}`);
}

const SCENARIOS: [string, () => void][] = [
  ["available", () => run("available", () => viewer.isAvailable().then(String))],
  ["missing", () => run("missing", files(["missing.txt"]))],
  ["outside", () => run("outside", () => shown(viewer.show({ files: [OUTSIDE] })))],
  ["text", () => run("text", files([`notes.${DOCUMENT}`]))],
  ["pictures", () => run("pictures", files([`one.${PICTURE}`, `two.${PICTURE}`], 1))],
  ["unhandled", () => run("unhandled", files(["sheet.xlsx"]))],
  ["video", () => run("video", files(["clip.mkv"]))],
  ["data", () => run("data", data)],
  ["keys", () => run("keys", data, "keys")],
  ["twice", () => run("twice", twice)],
  ["rust", () => run("rust", () => Probe.rustShow(platform.os === "web" ? "/smoke/notes.txt" : `${DIR}/notes.${DOCUMENT}`))],
];

if (platform.os === "web") {
  SCENARIOS.push(
    ["link", () => run("link", linkData, "link")],
    ["mixed", () => run("mixed", mixedData, "step")],
    ["unsupported", () => run("unsupported", unsupportedData)],
  );
}

function App() {
  void prepare().catch((error: unknown) => status.set(`prepare failed: ${String(error)}`));
  return (
    <View class="flex-1 gap-2 p-4">
      <Text testID="os" class="text-foreground">{platform.os}</Text>
      <Text testID="status" class="text-foreground">{status()}</Text>
      <Text testID="seen" class="text-foreground">{seen()}</Text>
      {SCENARIOS.map(([name, start]) => (
        <Text testID={name} role="button" onPress={start} class="rounded-(--radius) bg-muted px-3 py-2">
          {name}
        </Text>
      ))}
    </View>
  );
}

mount(App);
