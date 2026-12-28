import type { Result2, ViewerBackend } from "./backend";
import { asViewerError, viewerError, type ViewerError, type ViewerErrorCode } from "./errors";
import { MAX_FILES, type ShowDataParams, type ShowParams, type ViewerResult } from "./options";
import { rustBackend } from "./rust";

const ALLOWED_EXTENSIONS = new Set<string>([
  "jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "avif", "bmp", "tif", "tiff", "mp4", "m4v",
  "mov", "webm", "mkv", "avi", "mp3", "m4a", "aac", "wav", "flac", "ogg", "opus", "pdf", "txt",
  "md", "csv", "rtf", "doc", "docx", "xls", "xlsx", "ppt", "pptx",
]);

export interface MediaViewerArgs {
  backend?: ViewerBackend;
}

type Done = (result: Result2<ViewerResult, ViewerError>) => void;

export class MediaViewer {
  private readonly backend: ViewerBackend;
  private owner: number | null = null;
  private nextGeneration = 0;

  constructor(options: MediaViewerArgs = {}) {
    this.backend = options.backend ?? rustBackend();
  }

  async isAvailable(): Promise<boolean> {
    return this.backend.isAvailable();
  }

  show(params: ShowParams): Promise<ViewerResult> {
    const problem = invalidShow(params);
    if (problem !== undefined) return Promise.reject(viewerError(problem));
    const request: ShowParams = { files: [...params.files], index: params.index ?? 0 };
    return this.hold((done) => this.backend.startShow(request, done));
  }

  showData(params: ShowDataParams): Promise<ViewerResult> {
    const problem = invalidShowData(params);
    if (problem !== undefined) return Promise.reject(viewerError(problem));
    const request: ShowDataParams = {
      files: params.files.map(({ name, data }) => ({ name, data })),
      index: params.index ?? 0,
    };
    return this.hold((done) => {
      if (this.backend.startShowData === undefined) throw viewerError("ERR_MEDIA_VIEWER_NOT_AVAILABLE");
      this.backend.startShowData(request, done);
    });
  }

  private hold(start: (done: Done) => void): Promise<ViewerResult> {
    if (this.owner !== null) return Promise.reject(viewerError("ERR_MEDIA_VIEWER_IN_PROGRESS"));
    const generation = this.nextGeneration;
    this.nextGeneration += 1;
    this.owner = generation;
    return new Promise<ViewerResult>((resolve, reject) => {
      const done: Done = (result) => {
        if (this.owner !== generation) return;
        this.owner = null;
        if (result.ok) resolve(result.value);
        else reject(asViewerError(result.error));
      };
      try {
        start(done);
      } catch (error: unknown) {
        if (this.owner === generation) this.owner = null;
        reject(asViewerError(error));
      }
    });
  }
}

function invalidShow(params: ShowParams): ViewerErrorCode | undefined {
  const files = Array.isArray(params.files) ? params.files : [];
  if (files.length < 1 || files.length > MAX_FILES) return "ERR_MEDIA_VIEWER_INVALID_ARGUMENT";
  if (files.some((file) => typeof file !== "string" || !isAbsolute(file))) {
    return "ERR_MEDIA_VIEWER_INVALID_ARGUMENT";
  }
  if (!pointsAtOne(params.index, files.length)) return "ERR_MEDIA_VIEWER_INVALID_ARGUMENT";
  if (files.some((file) => !isAllowed(file))) return "ERR_MEDIA_VIEWER_UNSUPPORTED_TYPE";
  return undefined;
}

function invalidShowData(params: ShowDataParams): ViewerErrorCode | undefined {
  const files = Array.isArray(params.files) ? params.files : [];
  if (files.length < 1 || files.length > MAX_FILES) return "ERR_MEDIA_VIEWER_INVALID_ARGUMENT";
  if (files.some((file) => !isPlainName(file?.name) || !(file.data instanceof Uint8Array))) {
    return "ERR_MEDIA_VIEWER_INVALID_ARGUMENT";
  }
  if (!pointsAtOne(params.index, files.length)) return "ERR_MEDIA_VIEWER_INVALID_ARGUMENT";
  if (files.some((file) => !isAllowed(file.name))) return "ERR_MEDIA_VIEWER_UNSUPPORTED_TYPE";
  return undefined;
}

function pointsAtOne(index = 0, count: number): boolean {
  return Number.isInteger(index) && index >= 0 && index < count;
}

function isPlainName(name: unknown): boolean {
  if (typeof name !== "string" || name === "" || name === "." || name === "..") return false;
  let bytes = 0;
  for (const character of name) {
    const point = character.codePointAt(0) ?? 0;
    const control = point < 0x20 || (point >= 0x7f && point < 0xa0);
    if (control || character === "/" || character === "\\") return false;
    bytes += point < 0x80 ? 1 : point < 0x800 ? 2 : point < 0x10000 ? 3 : 4;
  }
  return bytes <= 255;
}

function isAbsolute(path: string): boolean {
  return (
    path.startsWith("/") ||
    path.startsWith("\\\\") ||
    /^[A-Za-z]:[\\/]/.test(path) ||
    /^\$\{(dataDir|cacheDir|homeDir|pluginDir)\}([\\/]|$)/.test(path)
  );
}

function isAllowed(path: string): boolean {
  const name = path.replace(/[\\/]+$/, "").split(/[\\/]/).pop() ?? "";
  if (name.includes(":") || name.endsWith(".") || name.endsWith(" ")) return false;
  const dot = name.lastIndexOf(".");
  if (dot <= 0) return false;
  return ALLOWED_EXTENSIONS.has(name.slice(dot + 1).toLowerCase());
}
