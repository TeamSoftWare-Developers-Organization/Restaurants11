import fs from "node:fs";
import path from "node:path";
import JavaScriptObfuscator from "javascript-obfuscator";

const CHUNKS_DIR = path.resolve("out/_next/static/chunks");

if (!fs.existsSync(CHUNKS_DIR)) {
  console.error(`[Obfuscator] Directory not found: ${CHUNKS_DIR}`);
  process.exit(1);
}

let count = 0;
let removedMaps = 0;
for (const entry of fs.readdirSync(CHUNKS_DIR, { withFileTypes: true })) {
  const filePath = path.join(CHUNKS_DIR, entry.name);
  if (entry.isFile() && entry.name.endsWith(".map")) {
    fs.unlinkSync(filePath);
    removedMaps += 1;
    continue;
  }
  if (entry.isFile() && entry.name.endsWith(".js")) {
    const code = fs.readFileSync(filePath, "utf8");
    const result = JavaScriptObfuscator.obfuscate(code, {
      compact: true,
      controlFlowFlattening: false,
      deadCodeInjection: false,
      stringArray: true,
      stringArrayEncoding: ["base64"],
      stringArrayThreshold: 0.75,
      sourceMap: false,
    });
    fs.writeFileSync(filePath, result.getObfuscatedCode(), "utf8");
    count += 1;
  }
}

console.log(`[Obfuscator] Obfuscated ${count} chunk files and removed ${removedMaps} source map(s).`);
