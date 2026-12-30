import { expect, test } from "nsh/test";
import { MediaViewer, asViewerError, memoryBackend, viewerError, type ViewerErrorCode } from "nsh-media-viewer";

const CODES: ViewerErrorCode[] = [
  "ERR_MEDIA_VIEWER_NOT_AVAILABLE",
  "ERR_MEDIA_VIEWER_INVALID_ARGUMENT",
  "ERR_MEDIA_VIEWER_UNSUPPORTED_TYPE",
  "ERR_MEDIA_VIEWER_FILE_NOT_FOUND",
  "ERR_MEDIA_VIEWER_IN_PROGRESS",
  "ERR_MEDIA_VIEWER_NO_WINDOW",
  "ERR_MEDIA_VIEWER_NO_APP",
  "ERR_MEDIA_VIEWER_ACCESS_DENIED",
  "ERR_MEDIA_VIEWER_FAILED",
];

test("every_code_is_constructible_with_its_message", () => {
  for (const code of CODES) {
    const error = viewerError(code);
    expect(error.code).toBe(code);
    expect(error.name).toBe("ViewerError");
    expect(error.message).not.toBe("");
  }
});

test("every_code_reaches_the_caller_from_a_failed_start", async () => {
  const backend = memoryBackend();
  const viewer = new MediaViewer({ backend });
  for (const code of CODES) {
    backend.failNextShow(code);
    await expect(viewer.show({ files: ["/media/a.pdf"] })).rejects.toMatchObject({ code });
    expect(backend.showsStarted()).toBe(0);
  }
});

test("every_code_reaches_the_caller_as_the_system_answer", async () => {
  const backend = memoryBackend();
  const viewer = new MediaViewer({ backend });
  for (const code of CODES) {
    const call = viewer.show({ files: ["/media/a.pdf"] });
    expect(backend.deliverShow(code)).toBe(true);
    await expect(call).rejects.toMatchObject({ code });
  }
});

test("a_native_rejection_keeps_its_code_and_an_unknown_one_is_a_backend_failure", () => {
  expect(asViewerError({ code: "ERR_MEDIA_VIEWER_NO_APP", message: "x" }).code).toBe(
    "ERR_MEDIA_VIEWER_NO_APP",
  );
  expect(
    asViewerError({ code: "ERR_NSH_HOST_ERROR", message: "ERR_MEDIA_VIEWER_NO_WINDOW: text" }).code,
  ).toBe("ERR_MEDIA_VIEWER_NO_WINDOW");
  expect(
    asViewerError({ code: "ERR_NSH_HOST_ERROR", message: "ERR_MEDIA_VIEWER_NOT_A_CODE: text" }).code,
  ).toBe("ERR_MEDIA_VIEWER_FAILED");
  expect(asViewerError(new Error("boom")).code).toBe("ERR_MEDIA_VIEWER_FAILED");
});
