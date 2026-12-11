import type { ViewerError } from "./errors";
import type { ShowParams, ViewerResult } from "./options";

export type Result2<T, E> = { ok: true; value: T } | { ok: false; error: E };

export interface ViewerBackend {
  isAvailable(): Promise<boolean>;
  startShow(params: ShowParams, done: (result: Result2<ViewerResult, ViewerError>) => void): void;
}
