// Integration check from a schemd workspace. No JS is used by cargo test.
import {
  readdirSync,
  readFileSync,
  writeFileSync,
  mkdtempSync,
  unlinkSync,
  rmdirSync,
} from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { execFileSync } from "node:child_process";
import {
  compileSchematic,
  parseSchematicFence,
  enumerateComponentPorts,
  buildNetlist,
} from "../../core/dist/index.js";

const dir = process.argv[2] ?? "../web/src/lib/content/schemd/1.9";
const examples = [];
for (const file of readdirSync(dir)
  .filter((f) => f.endsWith(".md"))
  .sort()) {
  const markdown = readFileSync(join(dir, file), "utf8");
  for (const [, info, source] of markdown.matchAll(
    /^```(schemd\b[^\n]*)\n(.*?)^```/gms,
  )) {
    const { document } = compileSchematic(source, parseSchematicFence(info));
    const nodes = document.components.map((c) => [
      c.id,
      c.kind,
      enumerateComponentPorts(c).map((p) => p.id),
    ]);
    const links = document.connections.map((c) => [
      c.from.componentId,
      c.from.port,
      c.to.componentId,
      c.to.port,
    ]);
    const nets = buildNetlist(document).nets.map((n) => [
      n.name ?? null,
      n.terminals.map((t) => t.componentId + "." + t.port).sort(),
    ]);
    examples.push({ info, source, nodes, links, nets });
  }
}
if (!examples.length) throw Error("No examples found");
const tmp = mkdtempSync(join(tmpdir(), "schemd-rs-"));
const input = join(tmp, "examples.json");
writeFileSync(input, JSON.stringify(examples));
try {
  execFileSync(
    "cargo",
    [
      "test",
      "--locked",
      "--test",
      "contract",
      "workspace",
      "--",
      "--ignored",
      "--nocapture",
    ],
    { env: { ...process.env, SCHEMD_EXAMPLES: input }, stdio: "inherit" },
  );
} finally {
  unlinkSync(input);
  rmdirSync(tmp);
}
