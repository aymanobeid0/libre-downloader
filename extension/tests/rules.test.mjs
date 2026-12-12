// Capture rules. Run: node extension/tests/rules.test.mjs
import { shouldCapture, DEFAULTS, extOf } from "../settings.js";
const s = { ...DEFAULTS };
const big = 50 * 2 ** 20;
const cases = [
  [{ url: "https://x/a.zip", filename: "/d/a.zip", totalBytes: big }, true],
  [{ url: "https://x/a.zip", filename: "/d/a.zip", totalBytes: 1000 }, false],
  [{ url: "https://x/a.zip", filename: "", totalBytes: -1 }, true],
  [{ url: "https://x/page", filename: "C:\\d\\notes.txt", totalBytes: big }, false],
  [{ url: "blob:https://x/1", filename: "a.zip", totalBytes: big }, false],
  [{ url: "https://x/a.iso", filename: "a.iso", totalBytes: big, incognito: true }, false],
  [{ url: "https://x/dl?id=3", filename: "/d/Setup.EXE", totalBytes: big }, true],
];
let bad = 0;
for (const [item, want] of cases) if (shouldCapture(item, s) !== want) { bad++; console.log("FAIL", item, want); }
if (shouldCapture({ url: "https://x/a.zip", filename: "a.zip", totalBytes: big }, { ...s, enabled: false })) bad++;
console.log(bad ? `${bad} failed` : "all rule checks passed");
if (extOf("a.tar.gz") !== "gz") bad++;
process.exit(bad ? 1 : 0);
