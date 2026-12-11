import { mount, signal, Text, View } from "nsh";
import { MediaViewer, ViewerError } from "nsh-media-viewer";
import { memoryBackend } from "nsh-media-viewer/memory";

const SAMPLES = [
  "/samples/sunrise.jpg",
  "/samples/walk.mp4",
  "/samples/field-recording.wav",
  "/samples/report.pdf",
];

const backend = memoryBackend();
const viewer = new MediaViewer({ backend });
const status = signal("ready");

function codeOf(error: unknown): string {
  return error instanceof ViewerError ? error.code : "unknown error";
}

function showSamples(): void {
  status.set("showing");
  viewer.show({ files: SAMPLES }).then(
    (result) => status.set(`shown ${result.status}`),
    (error: unknown) => status.set(codeOf(error)),
  );
  backend.deliverShow({ status: "closed" });
}

function App() {
  return (
    <View class="flex-1 gap-3 p-4">
      <Text testID="title" class="text-foreground">nsh-media-viewer demo</Text>
      <Text testID="status" class="text-foreground">{status()}</Text>
      <View class="gap-1">
        {SAMPLES.map((path) => (
          <Text class="text-foreground">{path.split("/").pop() ?? path}</Text>
        ))}
      </View>
      <Text testID="show" role="button" onPress={showSamples} class="rounded-(--radius) bg-muted px-3 py-2">
        Show
      </Text>
    </View>
  );
}

mount(App);
