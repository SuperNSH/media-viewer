import { mkdir, writeFile } from "fs/promises";
import { mount, platform, signal, Text, View } from "nsh";
import { MediaViewer, ViewerError, type DataFile, type ViewerResult } from "nsh-media-viewer";

const DIR = "${dataDir}/samples";
const SIDE = 240;
const SOUND_RATE = 8000;
const TONE_HERTZ = 440;

const viewer = new MediaViewer();
const status = signal("ready");

function ascii(text: string): Uint8Array {
  return Uint8Array.from(text, (character) => character.charCodeAt(0));
}

function picture(): Uint8Array {
  const header = 54;
  const row = SIDE * 3;
  const bytes = new Uint8Array(header + row * SIDE);
  const view = new DataView(bytes.buffer);
  bytes.set(ascii("BM"), 0);
  view.setUint32(2, bytes.length, true);
  view.setUint32(10, header, true);
  view.setUint32(14, 40, true);
  view.setInt32(18, SIDE, true);
  view.setInt32(22, SIDE, true);
  view.setUint16(26, 1, true);
  view.setUint16(28, 24, true);
  view.setUint32(34, row * SIDE, true);
  for (let y = 0; y < SIDE; y += 1) {
    for (let x = 0; x < SIDE; x += 1) {
      bytes.set([SIDE - 1 - x, y, x], header + y * row + x * 3);
    }
  }
  return bytes;
}

function sound(): Uint8Array {
  const header = 44;
  const bytes = new Uint8Array(header + SOUND_RATE);
  const view = new DataView(bytes.buffer);
  bytes.set(ascii("RIFF"), 0);
  view.setUint32(4, bytes.length - 8, true);
  bytes.set(ascii("WAVEfmt "), 8);
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, SOUND_RATE, true);
  view.setUint32(28, SOUND_RATE, true);
  view.setUint16(32, 1, true);
  view.setUint16(34, 8, true);
  bytes.set(ascii("data"), 36);
  view.setUint32(40, SOUND_RATE, true);
  for (let at = 0; at < SOUND_RATE; at += 1) {
    bytes[header + at] = Math.round(128 + 80 * Math.sin((2 * Math.PI * TONE_HERTZ * at) / SOUND_RATE));
  }
  return bytes;
}

function pdf(): Uint8Array {
  const content = "BT /F1 24 Tf 40 120 Td (nsh-media-viewer) Tj ET";
  const objects = [
    "<< /Type /Catalog /Pages 2 0 R >>",
    "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>",
    `<< /Length ${content.length} >>\nstream\n${content}\nendstream`,
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
  ];
  let text = "%PDF-1.4\n";
  const offsets = objects.map((object, at) => {
    const offset = text.length;
    text += `${at + 1} 0 obj\n${object}\nendobj\n`;
    return offset;
  });
  const table = text.length;
  const entries = offsets.map((offset) => `${String(offset).padStart(10, "0")} 00000 n \n`).join("");
  text += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n${entries}`;
  text += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${table}\n%%EOF\n`;
  return ascii(text);
}

const SAMPLES: DataFile[] = [
  { name: "gradient.bmp", data: picture() },
  { name: "tone.wav", data: sound() },
  { name: "page.pdf", data: pdf() },
  { name: "notes.txt", data: ascii("Shown by the system viewer.\n") },
];

async function present(index: number): Promise<ViewerResult> {
  if (platform.os === "web") return viewer.showData({ files: SAMPLES, index });
  await mkdir(DIR, { recursive: true });
  for (const { name, data } of SAMPLES) await writeFile(`${DIR}/${name}`, data);
  return viewer.show({ files: SAMPLES.map(({ name }) => `${DIR}/${name}`), index });
}

function codeOf(error: unknown): string {
  return error instanceof ViewerError ? error.code : String(error);
}

function show(index: number): void {
  status.set("showing");
  present(index).then(
    (result) => status.set(`shown ${result.status}`),
    (error: unknown) => status.set(codeOf(error)),
  );
}

function App() {
  return (
    <View class="flex-1 gap-3 p-4">
      <Text testID="title" class="text-foreground">nsh-media-viewer demo</Text>
      <Text testID="status" class="text-foreground">{status()}</Text>
      {SAMPLES.map(({ name }, index) => (
        <Text testID={name} role="button" onPress={() => show(index)} class="rounded-(--radius) bg-muted px-3 py-2">
          {name}
        </Text>
      ))}
    </View>
  );
}

mount(App);
