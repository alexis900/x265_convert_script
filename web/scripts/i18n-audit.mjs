import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, resolve } from "node:path";

const root = resolve("src");
const catalogDir = join(root, "i18n", "locales");

function keysFrom(file) {
  const text = readFileSync(file, "utf8");
  return new Set([...text.matchAll(/^\s*"([^"]+)":/gm)].map((match) => match[1]));
}

const es = keysFrom(join(catalogDir, "es.ts"));
const en = keysFrom(join(catalogDir, "en.ts"));
const errors = [];
for (const key of es) if (!en.has(key)) errors.push(`Missing in en: ${key}`);
for (const key of en) if (!es.has(key)) errors.push(`Missing in es: ${key}`);

function sourceFiles(dir) {
  const output = [];
  for (const entry of readdirSync(dir)) {
    const path = join(dir, entry);
    if (statSync(path).isDirectory()) {
      if (entry !== "i18n") output.push(...sourceFiles(path));
    } else if (/\.(ts|tsx)$/.test(entry)) {
      output.push(path);
    }
  }
  return output;
}

const source = sourceFiles(root).map((file) => readFileSync(file, "utf8")).join("\n");
const used = new Set([...source.matchAll(/\bt\(\s*"([^"]+)"/g)].map((match) => match[1]));
for (const match of source.matchAll(/"([a-z]+\.[A-Za-z0-9_.]+)"/g)) {
  if (es.has(match[1])) used.add(match[1]);
}
for (const key of used) {
  if (!es.has(key)) errors.push(`Used key missing in es: ${key}`);
  if (!en.has(key)) errors.push(`Used key missing in en: ${key}`);
}
for (const key of es) {
  if (!used.has(key)) errors.push(`Unused catalog key: ${key}`);
}
if (errors.length) {
  console.error(errors.join("\n"));
  process.exit(1);
}
console.log(`i18n audit OK (${es.size} keys, ${used.size} used)`);
