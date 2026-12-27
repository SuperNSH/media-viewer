import {
  NativeMediaViewer,
  type NativeShowDataParams,
  type NativeShowParams,
  type NativeViewerResult,
} from "nsh-media-viewer/native";
import type { Result2, ViewerBackend } from "./backend";
import { asViewerError, type ViewerError } from "./errors";
import type { ShowDataParams, ShowParams, ViewerResult, ViewerStatus } from "./options";

type Done = (result: Result2<ViewerResult, ViewerError>) => void;

export function rustBackend(): ViewerBackend {
  return new RustBackend();
}

function nativeParams(params: ShowParams): NativeShowParams {
  return { files: params.files, index: params.index ?? 0 };
}

function nativeDataParams(params: ShowDataParams): NativeShowDataParams {
  return { files: params.files, index: params.index ?? 0 };
}

function asViewerResult(result: NativeViewerResult): ViewerResult {
  return { status: result.status as ViewerStatus };
}

class RustBackend implements ViewerBackend {
  private readonly native = new NativeMediaViewer();

  isAvailable(): Promise<boolean> {
    return this.settle(() => this.native.isAvailable());
  }

  startShow(params: ShowParams, done: Done): void {
    this.answer(this.native.show(nativeParams(params)), done);
  }

  startShowData(params: ShowDataParams, done: Done): void {
    this.answer(this.native.showData(nativeDataParams(params)), done);
  }

  private answer(shown: Promise<NativeViewerResult>, done: Done): void {
    shown.then(
      (result) => done({ ok: true, value: asViewerResult(result) }),
      (error: unknown) => done({ ok: false, error: asViewerError(error) }),
    );
  }

  private async settle<T>(operation: () => Promise<T>): Promise<T> {
    try {
      return await operation();
    } catch (error) {
      throw asViewerError(error);
    }
  }
}
