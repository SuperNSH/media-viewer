import { signal, Text, View } from "nsh";
import { asViewerError, MediaViewer } from "nsh-media-viewer";

const viewer = new MediaViewer();

export function OpenFile(props: { path: string }) {
  const status = signal("ready");

  async function open() {
    try {
      const result = await viewer.show({ files: [props.path] });
      status.set(result.status);
    } catch (error: unknown) {
      status.set(asViewerError(error).code);
    }
  }

  return (
    <View class="gap-3 p-4">
      <Text class="text-foreground">{status()}</Text>
      <Text role="button" onPress={open}>Open file</Text>
    </View>
  );
}
