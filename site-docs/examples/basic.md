---
title: Sample Gallery Screen
summary: A screen that shows a list of files through the memory backend.
---

## Complete screen

This runs anywhere because the memory backend stands in for the viewer. Swap `new MediaViewer({ backend })` for `new MediaViewer()` and use real absolute paths to open the system viewer.

```tsx
import { mount, signal, Text, View } from "nsh";
import { asViewerError, MediaViewer } from "nsh-media-viewer";
import { memoryBackend } from "nsh-media-viewer/memory";

const files = ["/samples/sunrise.jpg", "/samples/report.pdf"];
const backend = memoryBackend();
const viewer = new MediaViewer({ backend });
const status = signal("ready");

function showSamples() {
  viewer.show({ files }).then(
    (result) => status.set(result.status),
    (error: unknown) => status.set(asViewerError(error).code),
  );
  backend.deliverShow({ status: "closed" });
}

function App() {
  return (
    <View class="flex-1 gap-3 p-4">
      <Text class="text-foreground">{status()}</Text>
      <Text role="button" onPress={showSamples}>Show</Text>
    </View>
  );
}

mount(App);
```

Full projects: [demo](https://github.com/SuperNSH/media-viewer/blob/master/examples/demo/App.tsx) and [Rust app](https://github.com/SuperNSH/media-viewer/blob/master/examples/rust-app/src/lib.rs).
