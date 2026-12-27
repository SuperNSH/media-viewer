import { expect, open, test } from "nsh/test";

test("the TSX viewer keeps the same contract as the Rust one", async () => {
  const app = await open("fixtures/contract.tsx");
  const report = () => app.texts("id:report")[0] ?? "running";
  await app.waitUntil(() => report() !== "running");
  expect(report()).toBe("contract holds");
});
