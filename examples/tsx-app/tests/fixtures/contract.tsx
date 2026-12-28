import { mount, signal, Text, View } from "nsh";
import {
  asViewerError,
  MediaViewer,
  memoryBackend,
  type ViewerBackend,
  type ViewerErrorCode,
} from "nsh-media-viewer";

const INVALID: ViewerErrorCode = "ERR_MEDIA_VIEWER_INVALID_ARGUMENT";
const UNSUPPORTED: ViewerErrorCode = "ERR_MEDIA_VIEWER_UNSUPPORTED_TYPE";
const BUSY: ViewerErrorCode = "ERR_MEDIA_VIEWER_IN_PROGRESS";
const BYTES = new Uint8Array([1, 2, 3]);

const failures: string[] = [];
const report = signal("running");

function check(name: string, got: unknown, want: unknown): void {
  const [left, right] = [JSON.stringify(got), JSON.stringify(want)];
  if (left !== right) failures.push(`${name}: got ${left}, want ${right}`);
}

function codeOf(answer: Promise<unknown>): Promise<string> {
  return answer.then(
    () => "resolved",
    (error: unknown) => asViewerError(error).code,
  );
}

async function paths(): Promise<void> {
  const backend = memoryBackend();
  const viewer = new MediaViewer({ backend });
  for (const root of ["dataDir", "cacheDir", "homeDir", "pluginDir"]) {
    const file = `\${${root}}/a.pdf`;
    const answer = viewer.show({ files: [file] });
    backend.deliverShow({ status: "closed" });
    check(`placeholder ${root}`, await codeOf(answer), "resolved");
    check(`placeholder ${root} reaches the backend`, backend.lastParams()?.files, [file]);
  }
  for (const file of ["a.pdf", "${other}/a.pdf", "${dataDir}a.pdf"]) {
    check(`refused ${file}`, await codeOf(viewer.show({ files: [file] })), INVALID);
  }
}

async function bytes(): Promise<void> {
  const backend = memoryBackend();
  const viewer = new MediaViewer({ backend });
  const named = (...names: string[]) => viewer.showData({ files: names.map((name) => ({ name, data: BYTES })) });
  for (const name of ["", ".", "..", "a/b.pdf", "a\\b.pdf", "a\u0007.pdf", `${"a".repeat(252)}.pdf`]) {
    check(`name ${JSON.stringify(name)}`, await codeOf(named(name)), INVALID);
  }
  check("no files", await codeOf(named()), INVALID);
  check("101 files", await codeOf(named(...Array.from({ length: 101 }, () => "a.pdf"))), INVALID);
  check("index past the end", await codeOf(viewer.showData({ files: [{ name: "a.pdf", data: BYTES }], index: 1 })), INVALID);
  check("page.html", await codeOf(named("page.html")), UNSUPPORTED);
  check("a stream name", await codeOf(named("a.exe:x.pdf")), UNSUPPORTED);
  check("nothing reached the backend", backend.showsStarted(), 0);

  const answer = viewer.showData({ files: [{ name: "a.pdf", data: BYTES }] });
  check("show during showData", await codeOf(viewer.show({ files: ["/a.pdf"] })), BUSY);
  check("showData during showData", await codeOf(named("b.pdf")), BUSY);
  check("index defaults to 0", backend.lastDataParams()?.index, 0);
  check("name reaches the backend", backend.lastDataParams()?.files[0]?.name, "a.pdf");
  check("bytes reach the backend", Array.from(backend.lastDataParams()?.files[0]?.data ?? []), [1, 2, 3]);
  backend.deliverShow({ status: "closed" });
  check("showData resolves", await codeOf(answer), "resolved");

  backend.failNextShow("ERR_MEDIA_VIEWER_NO_APP");
  check("failed start", await codeOf(named("a.pdf")), "ERR_MEDIA_VIEWER_NO_APP");
  const next = named("a.pdf");
  backend.deliverShow("ERR_MEDIA_VIEWER_ACCESS_DENIED");
  check("access denied", await codeOf(next), "ERR_MEDIA_VIEWER_ACCESS_DENIED");
}

async function withoutBytes(): Promise<void> {
  const pathsOnly: ViewerBackend = { isAvailable: async () => true, startShow: () => {} };
  const viewer = new MediaViewer({ backend: pathsOnly });
  for (const attempt of ["first", "second"]) {
    check(
      `${attempt} showData without startShowData`,
      await codeOf(viewer.showData({ files: [{ name: "a.pdf", data: BYTES }] })),
      "ERR_MEDIA_VIEWER_NOT_AVAILABLE",
    );
  }
}

async function statuses(): Promise<void> {
  const kept = asViewerError({ code: "ERR_MEDIA_VIEWER_FAILED", status: 5 });
  check("a status is kept", [kept.code, kept.status], ["ERR_MEDIA_VIEWER_FAILED", 5]);
  check("no status", asViewerError({ code: "ERR_MEDIA_VIEWER_NO_APP" }).status, undefined);
}

async function run(): Promise<void> {
  await paths();
  await bytes();
  await withoutBytes();
  await statuses();
  report.set(failures.length === 0 ? "contract holds" : failures.join("; "));
}

function App() {
  void run().catch((error: unknown) => report.set(`stopped: ${String(error)}`));
  return (
    <View class="flex-1 p-4">
      <Text testID="report" class="text-foreground">{report()}</Text>
    </View>
  );
}

mount(App);
