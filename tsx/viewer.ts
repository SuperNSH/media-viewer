import type { Result2, ViewerBackend } from "./backend";
import { asViewerError, viewerError, type ViewerError, type ViewerErrorCode } from "./errors";
import { MAX_FILES, type ShowParams, type ViewerResult } from "./options";
import { rustBackend } from "./rust";

const ALLOWED_EXTENSIONS = new Set<string>([
  "jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "avif", "bmp", "tif", "tiff", "mp4", "m4v",
  "mov", "webm", "mkv", "avi", "mp3", "m4a", "aac", "wav", "flac", "ogg", "opus", "pdf", "txt",
  "md", "csv", "rtf", "doc", "docx", "xls", "xlsx", "ppt", "pptx",
]);

export interface MediaViewerArgs {
  backend?: ViewerBackend;
}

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
    if (this.owner !== null) return Promise.reject(viewerError("ERR_MEDIA_VIEWER_IN_PROGRESS"));
    const generation = this.nextGeneration;
    this.nextGeneration += 1;
    this.owner = generation;
    const request: ShowParams = { files: [...params.files], index: params.index ?? 0 };
    return new Promise<ViewerResult>((resolve, reject) => {
      const done = (result: Result2<ViewerResult, ViewerError>) => {
        if (this.owner !== generation) return;
        this.owner = null;
        if (result.ok) resolve(result.value);
        else reject(asViewerError(result.error));
      };
      try {
        this.backend.startShow(request, done);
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
  const index = params.index ?? 0;
  if (!Number.isInteger(index) || index < 0 || index >= files.length) {
    return "ERR_MEDIA_VIEWER_INVALID_ARGUMENT";
  }
  if (files.some((file) => !isAllowed(file))) return "ERR_MEDIA_VIEWER_UNSUPPORTED_TYPE";
  return undefined;
}

function isAbsolute(path: string): boolean {
  return path.startsWith("/") || path.startsWith("\\\\") || /^[A-Za-z]:[\\/]/.test(path);
}

function isAllowed(path: string): boolean {
  const name = path.replace(/[\\/]+$/, "").split(/[\\/]/).pop() ?? "";
  if (name.includes(":") || name.endsWith(".") || name.endsWith(" ")) return false;
  const dot = name.lastIndexOf(".");
  if (dot <= 0) return false;
  return ALLOWED_EXTENSIONS.has(name.slice(dot + 1).toLowerCase());
}
