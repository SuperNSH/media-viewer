import { NativeMediaViewer, type NativeShowParams, type NativeViewerResult } from "nsh-media-viewer/native";
import type { Result2, ViewerBackend } from "./backend";
import { asViewerError, type ViewerError } from "./errors";
import type { ShowParams, ViewerResult, ViewerStatus } from "./options";

export function rustBackend(): ViewerBackend {
  return new RustBackend();
}

function nativeParams(params: ShowParams): NativeShowParams {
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

  startShow(params: ShowParams, done: (result: Result2<ViewerResult, ViewerError>) => void): void {
    this.native.show(nativeParams(params)).then(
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
