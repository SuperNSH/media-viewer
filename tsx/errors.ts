export type ViewerErrorCode =
  | "ERR_MEDIA_VIEWER_NOT_AVAILABLE"
  | "ERR_MEDIA_VIEWER_INVALID_ARGUMENT"
  | "ERR_MEDIA_VIEWER_UNSUPPORTED_TYPE"
  | "ERR_MEDIA_VIEWER_FILE_NOT_FOUND"
  | "ERR_MEDIA_VIEWER_IN_PROGRESS"
  | "ERR_MEDIA_VIEWER_NO_WINDOW"
  | "ERR_MEDIA_VIEWER_NO_APP"
  | "ERR_MEDIA_VIEWER_FAILED";

const MESSAGES: Record<ViewerErrorCode, string> = {
  ERR_MEDIA_VIEWER_NOT_AVAILABLE: "No system viewer is available on this device.",
  ERR_MEDIA_VIEWER_INVALID_ARGUMENT: "Give 1 to 100 absolute file paths, and an index that points at one of them.",
  ERR_MEDIA_VIEWER_UNSUPPORTED_TYPE: "Only photos, videos, audio, PDFs and documents on the allow list can be shown.",
  ERR_MEDIA_VIEWER_FILE_NOT_FOUND: "A file to show does not exist, or is not a file.",
  ERR_MEDIA_VIEWER_IN_PROGRESS: "Another show is already running. Wait for it to finish.",
  ERR_MEDIA_VIEWER_NO_WINDOW: "There is no window to show the viewer in right now.",
  ERR_MEDIA_VIEWER_NO_APP: "No app on this device can open this file.",
  ERR_MEDIA_VIEWER_FAILED: "The platform's viewer failed.",
};

const KNOWN = new Set<string>(Object.keys(MESSAGES));

export class ViewerError extends Error {
  readonly code: ViewerErrorCode;

  constructor(code: ViewerErrorCode) {
    super(MESSAGES[code]);
    this.name = "ViewerError";
    this.code = code;
  }
}

export function viewerError(code: ViewerErrorCode): ViewerError {
  return new ViewerError(code);
}

export function asViewerError(error: unknown): ViewerError {
  if (error instanceof ViewerError) return error;
  const raw = (error ?? {}) as { code?: unknown; message?: unknown };
  const code = typeof raw.code === "string" ? raw.code : "";
  const message = typeof raw.message === "string" ? raw.message : "";
  if (code === "ERR_NSH_HOST_ERROR") {
    const named = /^(ERR_MEDIA_VIEWER_[A-Z_]+): /.exec(message)?.[1];
    return named !== undefined && KNOWN.has(named)
      ? viewerError(named as ViewerErrorCode)
      : viewerError("ERR_MEDIA_VIEWER_FAILED");
  }
  return KNOWN.has(code) ? viewerError(code as ViewerErrorCode) : viewerError("ERR_MEDIA_VIEWER_FAILED");
}
