// Builds the companion release manifest only after exercising the real ABI.
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { gzipSync } from "node:zlib";
const artifact = "schemd_browser.wasm";
const bytes = readFileSync(
  new URL(
    "./target/wasm32-unknown-unknown/release/" + artifact,
    import.meta.url,
  ),
);
const module = new WebAssembly.Module(bytes);
assert.deepEqual(WebAssembly.Module.imports(module), []);
const api = new WebAssembly.Instance(module).exports;
assert.equal(api.schemd_abi(), 1);
assert.equal(api.schemd_input(540001), 0);
function compile(source, mode = "full", width = 0, height = 0, fence = {}) {
  const data = Buffer.concat(
    [
      source,
      fence.title ?? 'Ω "\n title',
      String(width),
      String(height),
      fence.labels ?? "both",
      fence.standard ?? "ieee",
      mode,
      fence.idPrefix ?? "play",
    ].flatMap((text) => {
      const bytes = Buffer.from(text),
        len = Buffer.alloc(4);
      len.writeUInt32LE(bytes.length);
      return [len, bytes];
    }),
  );
  const dest = api.schemd_input(data.length);
  assert(dest);
  new Uint8Array(api.memory.buffer, dest, data.length).set(data);
  const addr = api.schemd_compile();
  const buf = Buffer.from(api.memory.buffer, addr, api.schemd_length());
  const fields = [];
  for (let i = 0; i < buf.length;) {
    const n = buf.readUInt32LE(i);
    i += 4;
    fields.push(buf.toString("utf8", i, i + n));
    i += n;
  }
  return fields;
}
const source = 'resistor:R1 "10 k\\Omega" at (120,120) #blue';
const [ok, svg, doc, snapshot] = compile(source);
assert.equal(ok, "ok");
assert(svg.includes('data-node-id="R1"'));
assert.equal(JSON.parse(doc).components[0].id, "R1");
assert(snapshot.startsWith("schemd-snapshot"));
assert.equal(compile(source, "full", 64, 64)[0], "error");
assert.equal(compile("bad\nbroken")[0], "error");
assert.equal(compile(source, "unknown").length, 0);
assert.equal(compile(source.repeat(4000)).length, 0);
assert.equal(compile(source)[1], svg);
assert(!compile(source, "light")[1].includes("currentColor"));
const manifest = JSON.parse(
  readFileSync(new URL("../../schemd-core.json", import.meta.url)),
);
const version = readFileSync(
  new URL("../../Cargo.toml", import.meta.url),
  "utf8",
).match(/^version = "([^"]+)"/m)[1];
const runtime = {
  schema: 1,
  abi: 1,
  version,
  core: manifest.core,
  digest: manifest.digest,
  artifact,
  bytes: bytes.length,
  sha256: createHash("sha256").update(bytes).digest("hex"),
};
assert(bytes.length < 600 * 1024);
assert(gzipSync(bytes).length < 220 * 1024);
writeFileSync(
  new URL("./target/browser.json", import.meta.url),
  JSON.stringify(runtime, null, 2) + "\n",
);
console.log(runtime, gzipSync(bytes).length, "gzip bytes");

if (process.argv[2]) {
  const examples = JSON.parse(readFileSync(process.argv[2]));
  for (const e of examples) {
    const fence = { ...e.fence, idPrefix: "" };
    const [ok, svg, json, snapshot] = compile(
      e.source,
      "full",
      fence.bounds?.width,
      fence.bounds?.height,
      fence,
    );
    assert.equal(ok, "ok", e.info);
    for (const [key, value] of Object.entries({ full: svg, json, snapshot })) {
      assert(value === e[key], e.info + " " + key + " differs");
    }
  }
  console.log(examples.length, "browser examples match TypeScript");
}
