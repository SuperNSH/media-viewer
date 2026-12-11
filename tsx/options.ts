export const MAX_FILES = 100;

export interface ShowParams {
  files: string[];
  index?: number;
}

export type ViewerStatus = "closed" | "opened";

export interface ViewerResult {
  status: ViewerStatus;
}
