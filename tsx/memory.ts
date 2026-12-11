import type { Result2, ViewerBackend } from "./backend";
import { viewerError, type ViewerError, type ViewerErrorCode } from "./errors";
import type { ShowParams, ViewerResult } from "./options";

export interface MemoryViewerConfig {
  available?: boolean;
}

export interface MemoryViewer extends ViewerBackend {
  failNextShow(code: ViewerErrorCode): void;
  pendingShow(): boolean;
  deliverShow(answer: ViewerResult | ViewerErrorCode): boolean;
  showsStarted(): number;
  lastParams(): ShowParams | undefined;
  setAvailable(value: boolean): void;
}

export function memoryBackend(config: MemoryViewerConfig = {}): MemoryViewer {
  let available = config.available ?? true;
  let nextStartError: ViewerErrorCode | null = null;
  let waiting: ((result: Result2<ViewerResult, ViewerError>) => void) | null = null;
  let shows = 0;
  let last: ShowParams | undefined;

  return {
    isAvailable: async () => available,
    startShow: (params, done) => {
      last = params;
      if (nextStartError !== null) {
        const code = nextStartError;
        nextStartError = null;
        throw viewerError(code);
      }
      shows += 1;
      waiting = done;
    },
    failNextShow: (code) => {
      nextStartError = code;
    },
    pendingShow: () => waiting !== null,
    deliverShow: (answer) => {
      const done = waiting;
      waiting = null;
      done?.(typeof answer === "string" ? { ok: false, error: viewerError(answer) } : { ok: true, value: answer });
      return done !== null;
    },
    showsStarted: () => shows,
    lastParams: () => last,
    setAvailable: (value) => {
      available = value;
    },
  };
}
