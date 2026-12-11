import { expect, test } from "nsh/test";
import { MediaViewer, memoryBackend, type ViewerResult } from "nsh-media-viewer";

const INVALID = "ERR_MEDIA_VIEWER_INVALID_ARGUMENT";
const UNSUPPORTED = "ERR_MEDIA_VIEWER_UNSUPPORTED_TYPE";
const IN_PROGRESS = "ERR_MEDIA_VIEWER_IN_PROGRESS";
const FAILED = "ERR_MEDIA_VIEWER_FAILED";

const ALLOWED = [
  "jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "avif", "bmp", "tif", "tiff", "mp4", "m4v",
  "mov", "webm", "mkv", "avi", "mp3", "m4a", "aac", "wav", "flac", "ogg", "opus", "pdf", "txt",
  "md", "csv", "rtf", "doc", "docx", "xls", "xlsx", "ppt", "pptx",
];

function closed(): ViewerResult {
  return { status: "closed" };
}

function opened(): ViewerResult {
  return { status: "opened" };
}

function many(count: number): string[] {
  return Array.from({ length: count }, (_, index) => `/media/${index}.pdf`);
}

test("an_empty_list_is_refused_before_any_other_check", async () => {
  const backend = memoryBackend();
  const viewer = new MediaViewer({ backend });
  await expect(viewer.show({ files: [] })).rejects.toMatchObject({ code: INVALID });
  expect(backend.showsStarted()).toBe(0);
});

test("more_than_max_files_is_refused_and_max_is_allowed", async () => {
  const backend = memoryBackend();
  const viewer = new MediaViewer({ backend });
  await expect(viewer.show({ files: many(101) })).rejects.toMatchObject({ code: INVALID });
  expect(backend.showsStarted()).toBe(0);

  const call = viewer.show({ files: many(100) });
  expect(backend.deliverShow(closed())).toBe(true);
  expect((await call).status).toBe("closed");
});

test("a_relative_path_is_refused_before_its_extension_is_read", async () => {
  const backend = memoryBackend();
  const viewer = new MediaViewer({ backend });
  for (const files of [["notes.txt"], ["file:///tmp/a.pdf"], ["run.exe"], [""]]) {
    await expect(viewer.show({ files })).rejects.toMatchObject({ code: INVALID });
  }
  expect(backend.showsStarted()).toBe(0);
});

test("an_index_must_point_at_a_listed_file", async () => {
  const backend = memoryBackend();
  const viewer = new MediaViewer({ backend });
  const files = ["/media/a.pdf", "/media/b.pdf"];
  for (const index of [2, 5, -1, 0.5]) {
    await expect(viewer.show({ files, index })).rejects.toMatchObject({ code: INVALID });
  }
  expect(backend.showsStarted()).toBe(0);

  const call = viewer.show({ files, index: 1 });
  expect(backend.deliverShow(closed())).toBe(true);
  expect((await call).status).toBe("closed");
});

test("every_allowed_extension_reaches_the_backend", async () => {
  const backend = memoryBackend();
  const viewer = new MediaViewer({ backend });
  for (const extension of ALLOWED) {
    const call = viewer.show({ files: [`/media/sample.${extension}`] });
    expect(backend.deliverShow(closed())).toBe(true);
    expect((await call).status).toBe("closed");
  }
  expect(backend.showsStarted()).toBe(ALLOWED.length);
});

test("upper_case_extensions_are_allowed", async () => {
  const backend = memoryBackend();
  const viewer = new MediaViewer({ backend });
  for (const file of ["/media/PHOTO.JPG", "/media/Clip.Mp4"]) {
    const call = viewer.show({ files: [file] });
    expect(backend.deliverShow(closed())).toBe(true);
    await call;
  }
});

test("refused_extensions_are_unsupported_type", async () => {
  const backend = memoryBackend();
  const viewer = new MediaViewer({ backend });
  const refused = [
    "/media/run.exe",
    "/media/script.sh",
    "/media/page.html",
    "/media/image.svg",
    "/media/README",
    "/media/.pdf",
    "/media/report.",
    "/media/archive.zip",
    "/media/notes.txt.exe",
    "/media/a.pdf.",
    "/media/a.pdf ",
    "/media/a.exe:x.pdf",
  ];
  for (const file of refused) {
    await expect(viewer.show({ files: [file] })).rejects.toMatchObject({ code: UNSUPPORTED });
  }
  expect(backend.showsStarted()).toBe(0);
});

test("a_second_show_is_refused_while_one_is_up", async () => {
  const backend = memoryBackend();
  const viewer = new MediaViewer({ backend });
  const first = viewer.show({ files: ["/media/a.pdf"] });
  await expect(viewer.show({ files: ["/media/b.pdf"] })).rejects.toMatchObject({ code: IN_PROGRESS });
  expect(backend.showsStarted()).toBe(1);
  expect(backend.deliverShow(opened())).toBe(true);
  expect((await first).status).toBe("opened");
});

test("the_checks_run_before_the_in_progress_check", async () => {
  const backend = memoryBackend();
  const viewer = new MediaViewer({ backend });
  const first = viewer.show({ files: ["/media/a.pdf"] });
  await expect(viewer.show({ files: [] })).rejects.toMatchObject({ code: INVALID });
  await expect(viewer.show({ files: ["/media/b.exe"] })).rejects.toMatchObject({ code: UNSUPPORTED });
  expect(backend.deliverShow(closed())).toBe(true);
  expect((await first).status).toBe("closed");
});

test("a_failed_start_frees_the_slot", async () => {
  const backend = memoryBackend();
  const viewer = new MediaViewer({ backend });
  backend.failNextShow("ERR_MEDIA_VIEWER_NO_APP");
  await expect(viewer.show({ files: ["/media/a.pdf"] })).rejects.toMatchObject({
    code: "ERR_MEDIA_VIEWER_NO_APP",
  });
  expect(backend.showsStarted()).toBe(0);

  const next = viewer.show({ files: ["/media/a.pdf"] });
  expect(backend.deliverShow(closed())).toBe(true);
  expect((await next).status).toBe("closed");
});

test("both_statuses_reach_the_caller", async () => {
  const backend = memoryBackend();
  const viewer = new MediaViewer({ backend });
  const closedCall = viewer.show({ files: ["/media/a.pdf"] });
  backend.deliverShow(closed());
  expect((await closedCall).status).toBe("closed");

  const openedCall = viewer.show({ files: ["/media/a.pdf"] });
  backend.deliverShow(opened());
  expect((await openedCall).status).toBe("opened");
});

test("a_backend_failure_reaches_the_caller_with_its_code", async () => {
  const backend = memoryBackend();
  const viewer = new MediaViewer({ backend });
  const call = viewer.show({ files: ["/media/a.pdf"] });
  expect(backend.deliverShow(FAILED)).toBe(true);
  await expect(call).rejects.toMatchObject({ code: FAILED });

  const next = viewer.show({ files: ["/media/a.pdf"] });
  backend.deliverShow(closed());
  expect((await next).status).toBe("closed");
});

test("a_show_answers_once", async () => {
  const backend = memoryBackend();
  const viewer = new MediaViewer({ backend });
  const call = viewer.show({ files: ["/media/a.pdf"] });
  expect(backend.deliverShow(closed())).toBe(true);
  expect((await call).status).toBe("closed");
  expect(backend.deliverShow(opened())).toBe(false);
});

test("availability_passes_through_the_backend", async () => {
  const backend = memoryBackend();
  const viewer = new MediaViewer({ backend });
  expect(await viewer.isAvailable()).toBe(true);
  backend.setAvailable(false);
  expect(await viewer.isAvailable()).toBe(false);
});

test("the_backend_gets_the_params_as_given", async () => {
  const backend = memoryBackend();
  const viewer = new MediaViewer({ backend });
  const call = viewer.show({ files: ["/media/a.pdf", "/media/b.mp4"], index: 1 });
  expect(backend.lastParams()).toEqual({ files: ["/media/a.pdf", "/media/b.mp4"], index: 1 });
  backend.deliverShow(closed());
  await call;

  const defaulted = viewer.show({ files: ["/media/a.pdf"] });
  expect(backend.lastParams()).toEqual({ files: ["/media/a.pdf"], index: 0 });
  backend.deliverShow(closed());
  await defaulted;
});
