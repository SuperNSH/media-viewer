import { mount, signal, Text, View } from "nsh";
import { MediaViewer, memoryBackend, ViewerError } from "nsh-media-viewer";

const backend = memoryBackend();
const viewer = new MediaViewer({ backend });

const message = signal("nothing yet");

function codeOf(error: unknown): string {
  return error instanceof ViewerError ? error.code : "unknown error";
}

function showPhoto() {
  message.set("showing");
  viewer.show({ files: ["/photos/cat.jpg"] }).then(
    (result) => message.set(`show ${result.status}`),
    (error: unknown) => message.set(codeOf(error)),
  );
  backend.deliverShow({ status: "closed" });
}

function App() {
  return (
    <View class="flex-1 gap-3 p-4">
      <Text testID="title" class="text-foreground">nsh-media-viewer</Text>
      <Text testID="message" class="text-foreground">{message()}</Text>
      <Text testID="show" role="button" onPress={showPhoto} class="rounded-(--radius) bg-muted px-3 py-2">
        Show photo
      </Text>
    </View>
  );
}

mount(App);
