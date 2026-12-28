import type { Result2, ViewerBackend } from "./backend";
import { viewerError, type ViewerError, type ViewerErrorCode } from "./errors";
import type { ShowDataParams, ShowParams, ViewerResult } from "./options";

export interface MemoryViewerConfig {
  available?: boolean;
}

export interface MemoryViewer extends ViewerBackend {
  startShowData(params: ShowDataParams, done: Done): void;
  failNextShow(code: ViewerErrorCode): void;
  pendingShow(): boolean;
  deliverShow(answer: ViewerResult | ViewerErrorCode): boolean;
  showsStarted(): number;
  lastParams(): ShowParams | undefined;
  lastDataParams(): ShowDataParams | undefined;
  setAvailable(value: boolean): void;
}

type Done = (result: Result2<ViewerResult, ViewerError>) => void;

export function memoryBackend(config: MemoryViewerConfig = {}): MemoryViewer {
  let available = config.available ?? true;
  let nextStartError: ViewerErrorCode | null = null;
  let waiting: Done | null = null;
  let shows = 0;
  let last: ShowParams | undefined;
  let lastData: ShowDataParams | undefined;

  const start = (done: Done) => {
    if (nextStartError !== null) {
      const code = nextStartError;
      nextStartError = null;
      throw viewerError(code);
    }
    shows += 1;
    waiting = done;
  };

  return {
    isAvailable: async () => available,
    startShow: (params, done) => {
      last = params;
      start(done);
    },
    startShowData: (params, done) => {
      lastData = params;
      start(done);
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
    lastDataParams: () => lastData,
    setAvailable: (value) => {
      available = value;
    },
  };
}
