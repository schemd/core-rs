// Compare both compilers on random, valid options for every component kind.
//   node tools/sweep.mjs [seed] [cases per kind]
//   node tools/sweep.mjs --write    refresh the fixed cases in tests/sweep.json
// Needs a built TypeScript core in ../core. No JS is used by cargo test.
import {
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { execFileSync } from "node:child_process";
import {
  compileSchematic,
  enumerateComponentPorts,
  parseSchematicFence,
} from "../../core/dist/index.js";

const write = process.argv[2] === "--write";
const seed = write ? 1 : Number(process.argv[2] ?? 1);
const perKind = write ? 3 : Number(process.argv[3] ?? 14);
const { components } = JSON.parse(
  readFileSync("tests/contract.json", "utf8"),
).language;

let state = seed >>> 0;
function random() {
  state = (state + 0x6d2b79f5) | 0;
  let t = Math.imul(state ^ (state >>> 15), 1 | state);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
}
const int = (min, max) => min + Math.floor(random() * (max - min + 1));
const pick = (list) => list[int(0, list.length - 1)];
const chance = (p) => random() < p;

const WORDS = ["R", "10k", "clk", "Ready", "x_1", "\\alpha", "V_{out}", "a^2", "Ω", "wide words here", "é", "\\pi/2", "@1", "VAL"];
const words = (n) => Array.from({ length: int(1, n) }, () => pick(WORDS)).join(" ");
// Shapes change at small counts, so most counts stay small.
const number = (min, max) => int(min, chance(0.85) ? Math.min(max, min + 7) : max);
function value(o) {
  switch (o.type) {
    case "enum":
      return pick(o.values);
    case "integer":
      return number(o.min, o.max);
    case "number":
      return int(o.min, Math.min(o.max, 700)) + pick([0, 0, 0.5, 0.25, 0.125, 0.375, 0.001, 0.333]);
    case "rows":
      return Array.from({ length: int(1, 4) }, () => words(4)).join("; ");
    case "text":
      return words(2);
    case "pins":
      return Array.from({ length: int(1, 6) }, (_, i) =>
        o.name === "left" && i === 0 && chance(0.2)
          ? "VAL"
          : o.name[0].toUpperCase() + pick(["", "X", "LONGNAME"]) + i
      ).join(",");
    default:
      throw Error(o.type);
  }
}
function part(kind) {
  const { options, conflicts, requiresOneOf } = components[kind];
  const chosen = new Map();
  for (const o of options) if (chance(0.45)) chosen.set(o.name, value(o));
  for (const o of options) {
    const allowed = o.valuesByType?.[chosen.get("type")];
    if (allowed && chosen.has(o.name)) chosen.set(o.name, pick(allowed));
  }
  for (const [a, b] of conflicts ?? [])
    if (chosen.has(a) && chosen.has(b)) chosen.delete(pick([a, b]));
  if (requiresOneOf && !requiresOneOf.some((k) => chosen.has(k)))
    chosen.set("left", "A,B");
  const at = () => int(-40, 400) + pick([0, 0, 0, 0.5, 0.125]);
  const tail = [...chosen].map(([k, v]) => `${k}=${typeof v === "string" && /[^\w-]/.test(v) ? `"${v}"` : v}`);
  const label = chance(0.7) ? ` "${words(3)}"` : "";
  const color = pick(["#blue", "#amber", "#brand", "#ff8800"]);
  return `${kind}:X${label} at (${at()}, ${at()}) ${color}${tail.length ? ` [${tail.join(" ")}]` : ""}`;
}
// Fitted parts change shape only when a wire arrives, so give some of them one.
// Each wire is on its own side and meets a terminal of a far part, which keeps
// routes straight and leaves this check to the symbols.
function wired(source) {
  if (!source.includes("fit=wires") || chance(0.3)) return source;
  const part = compileSchematic(source, parseSchematicFence("schemd")).document.components[0];
  const ports = enumerateComponentPorts(part);
  let out = source;
  for (const [side, id, x] of [[-1, "L", -300], [1, "M", 300]]) {
    const list = ports.filter((p) => p.normal.x === side);
    if (!list.length || chance(0.4)) continue;
    const count = list.length > 1 && chance(0.35) ? Math.min(list.length, int(2, 3)) : 1;
    const picked = list.slice(0, count);
    picked.forEach((pin, idx) => {
      const pid = count === 1 ? id : `${id}${idx + 1}`;
      const y = Math.round(part.y) + (count === 1 ? int(-60, 60) : -80 + idx * 80);
      out += `\nport:${pid} at (${Math.round(part.x) + x}, ${y}) #blue`;
      out += side < 0 ? `\n${pid}.out -> X.${pin.id} #blue` : `\nX.${pin.id} -> ${pid}.in #blue`;
    });
  }
  return out;
}
const FENCES = ["schemd", "schemd", "schemd", 'schemd labels="none"', 'schemd labels="id"', 'schemd labels="value"', 'schemd standard="iec"'];

const cases = [];
let rejected = 0;
for (const kind of Object.keys(components)) {
  for (let made = 0, tries = 0; made < perKind; tries++) {
    if (tries > perKind * 20) throw Error(`cannot make valid cases for ${kind}`);
    const info = pick(FENCES);
    try {
      const source = wired(part(kind));
      const fence = parseSchematicFence(info);
      const render = (mode) => compileSchematic(source, { ...fence, mode });
      const { document, svg } = render("default");
      const full = render("full").svg;
      cases.push({ info, source, json: JSON.stringify(document), svg, embedded: render("embedded-css").svg, full });
      made++;
    } catch (error) {
      if (error.name !== "SchematicSyntaxError") throw error;
      rejected++;
    }
  }
}

const FIELDS = ["json", "svg", "embedded", "full"];
if (write) {
  // Digests keep the file small. FNV-1a needs no dependency on the Rust side.
  const digest = (text) => {
    let n = 0xcbf29ce484222325n;
    for (const b of Buffer.from(text)) n = BigInt.asUintN(64, (n ^ BigInt(b)) * 0x100000001b3n);
    return n.toString(16).padStart(16, "0");
  };
  const lines = cases.map((c) => JSON.stringify([c.info, c.source, ...FIELDS.map((f) => digest(c[f]))]));
  writeFileSync("tests/sweep.json", `[\n${lines.join(",\n")}\n]\n`);
  console.log(`${cases.length} fixed cases written`);
}

const tmp = mkdtempSync(join(tmpdir(), "schemd-sweep-"));
const [input, output] = ["in.json", "out.json"].map((f) => join(tmp, f));
let actual;
try {
  writeFileSync(input, JSON.stringify(cases));
  execFileSync(
    "cargo",
    ["test", "--quiet", "--locked", "--test", "sweep", "random", "--", "--ignored"],
    { env: { ...process.env, SCHEMD_SWEEP: input, SCHEMD_ACTUAL: output }, stdio: ["ignore", "ignore", "inherit"] },
  );
  actual = JSON.parse(readFileSync(output, "utf8"));
} finally {
  rmSync(tmp, { recursive: true });
}
let same = 0;
const byKind = new Map();
cases.forEach((c, i) => {
  const wrong = actual[i].error ? "error" : FIELDS.find((f) => actual[i][f] !== c[f]);
  if (!wrong) return same++;
  const kind = c.source.split(":")[0];
  if (!byKind.has(kind)) byKind.set(kind, []);
  byKind.get(kind).push([c, actual[i], wrong]);
});
const show = Number(process.env.SHOW ?? 1);
for (const [kind, list] of byKind) {
  console.log(`\n${kind}: ${list.length} differ`);
  for (const [c, a, wrong] of list.slice(0, show)) {
    console.log(`  ${c.info}\n  ${c.source.replaceAll("\n", "\n  ")}`);
    if (wrong === "error") {
      console.log(`  error: ${a.error}`);
      continue;
    }
    let n = 0;
    while (c[wrong][n] === a[wrong][n]) n++;
    const from = Math.max(0, n - 60);
    console.log(`  ${wrong} at ${n}\n    core ${c[wrong].slice(from, n + 100)}\n    rust ${a[wrong].slice(from, n + 100)}`);
  }
}
console.log(`\nseed ${seed}: ${same} of ${cases.length} cases identical (${rejected} invalid draws skipped)`);
if (same < cases.length) process.exitCode = 1;
