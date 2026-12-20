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
assert.equal(api.schemd_input(0), 0);
assert.equal(api.schemd_input(540001), 0);
assert.equal(api.schemd_compile(), 0);
assert.equal(api.schemd_length(), 0);

function sendRaw(data) {
  const dest = api.schemd_input(data.length);
  assert(dest > 0);
  new Uint8Array(api.memory.buffer, dest, data.length).set(data);
  const addr = api.schemd_compile();
  const len = api.schemd_length();
  if (len === 0) {
    assert.equal(addr, 0, "empty reply must return null pointer");
    return [];
  }
  assert(addr > 0);
  const buf = Buffer.from(api.memory.buffer, addr, len);
  const fields = [];
  for (let i = 0; i < buf.length;) {
    const n = buf.readUInt32LE(i);
    i += 4;
    assert(i + n <= buf.length, "truncated response field");
    fields.push(buf.toString("utf8", i, i + n));
    i += n;
  }
  return fields;
}

function encodeFields(values) {
  return Buffer.concat(
    values.flatMap((text) => {
      const encoded = Buffer.from(text);
      const len = Buffer.alloc(4);
      len.writeUInt32LE(encoded.length);
      return [len, encoded];
    }),
  );
}

function compile(source, mode = "full", width = 0, height = 0, fence = {}) {
  return sendRaw(
    encodeFields([
      source,
      fence.title ?? "Engineering schematic",
      String(width),
      String(height),
      fence.labels ?? "both",
      fence.standard ?? "ieee",
      mode,
      fence.idPrefix ?? "play",
    ]),
  );
}

const source = 'resistor:R1 "10 k\\Omega" at (120,120) #blue';
const [ok, svg, doc, snapshot, sx, sy, sw, sh, formatted] = compile(
  source,
  "full",
  0,
  0,
  { title: 'Ω "\n title' },
);
assert.equal(ok, "ok");
assert(svg.includes('data-node-id="R1"'));
assert.equal(JSON.parse(doc).components[0].id, "R1");
assert(snapshot.startsWith("schemd-snapshot"));
assert(Number.isFinite(Number(sx)) && Number.isFinite(Number(sy)));
assert(Number(sw) > 0 && Number(sh) > 0);
assert(formatted.includes("resistor:R1"));

// Calling schemd_compile twice without schemd_input must fail cleanly with null + 0.
assert.equal(api.schemd_compile(), 0);
assert.equal(api.schemd_length(), 0);

// All five output modes.
const [okDefault, svgDefault] = compile(source, "default");
assert.equal(okDefault, "ok");
assert(svgDefault.includes("<figure") && !svgDefault.includes("data-node-id="));
const [okEmbedded, svgEmbedded] = compile(source, "embedded-css");
assert.equal(okEmbedded, "ok");
assert(svgEmbedded.includes("<style>"));
const [okLight, svgLight] = compile(source, "light");
assert.equal(okLight, "ok");
assert(svgLight.startsWith("<svg ") && !svgLight.includes("currentColor") && !svgLight.includes("var(--"));
const [okDark, svgDark] = compile(source, "dark");
assert.equal(okDark, "ok");
assert(svgDark.startsWith("<svg ") && !svgDark.includes("currentColor") && !svgDark.includes("var(--"));
assert.notEqual(svgLight, svgDark);

// Determinism across repeated calls.
assert.equal(compile(source, "full", 0, 0, { title: 'Ω "\n title' })[1], svg);

// Structured error frame (7 fields per diagnostic) and multi-error diagnose.
const boundsErr = compile(source, "full", 64, 64);
assert.equal(boundsErr[0], "error");
assert.equal((boundsErr.length - 1) % 7, 0);

const multi = compile(
  "resister:R1 at (100,100) #amber\nresistor:R2 at (300,100) #amber [standrad=iec]",
);
assert.equal(multi[0], "error");
assert.equal(multi.length, 1 + 2 * 7);
assert.equal(multi[1], "reference");
assert.equal(multi[2], "unknown-kind");
assert.equal(multi[3], "1");
assert(multi[7].includes("resistor"));
assert.equal(multi[8], "option");
assert.equal(multi[9], "malformed-option");
assert.equal(multi[10], "2");

// Valid frame exceeding source_characters returns a structured limit error, not an empty reply.
const tooLong = compile(source.repeat(4000));
assert.equal(tooLong[0], "error");
assert.equal(tooLong[1], "limit");

// Invalid mode is rejected upfront for BOTH valid and invalid source.
assert.equal(compile(source, "unknown").length, 0);
assert.equal(compile("not valid syntax", "unknown").length, 0);

// Malformed frames and invalid protocol fields return empty reply (null + 0).
assert.equal(compile(source, "full", 0, 100).length, 0);
assert.equal(compile(source, "full", 63, 64).length, 0);
assert.equal(compile(source, "full", 4097, 100).length, 0);
assert.equal(compile(source, "full", 0, 0, { labels: "bogus" }).length, 0);
assert.equal(compile(source, "full", 0, 0, { standard: "ansi" }).length, 0);
assert.equal(compile(source, "full", 0, 0, { idPrefix: "x".repeat(65) }).length, 0);
assert.equal(sendRaw(Buffer.from([5, 0, 0, 0, 65])).length, 0); // truncated field
assert.equal(
  sendRaw(
    Buffer.concat([
      encodeFields([source, "T", "0", "0", "both", "ieee", "full", ""]),
      Buffer.from([0]),
    ]),
  ).length,
  0,
); // trailing byte
assert.equal(
  sendRaw(
    Buffer.concat([
      Buffer.from([2, 0, 0, 0, 0xff, 0xfe]),
      encodeFields(["T", "0", "0", "both", "ieee", "full", ""]),
    ]),
  ).length,
  0,
); // invalid UTF-8

const manifest = JSON.parse(
  readFileSync(new URL("../../schemd-core.json", import.meta.url)),
);
const cargoToml = readFileSync(
  new URL("../../Cargo.toml", import.meta.url),
  "utf8",
);
const pkgBlock = cargoToml.match(/\[package\][\s\S]*?(?=\n\[|$)/)?.[0] ?? "";
const version = pkgBlock.match(/^version\s*=\s*"([^"]+)"/m)?.[1];
assert(version, "could not read [package].version from Cargo.toml");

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
    const w = fence.bounds?.width ?? 0;
    const h = fence.bounds?.height ?? 0;
    const [okFull, full, json, snap, x, y, width, height, format] = compile(
      e.source,
      "full",
      w,
      h,
      fence,
    );
    assert.equal(okFull, "ok", e.info);
    assert.equal(full, e.full, e.info + " full differs");
    assert.equal(json, e.json, e.info + " json differs");
    assert.equal(snap, e.snapshot, e.info + " snapshot differs");
    assert.equal(format, e.format, e.info + " format differs");
    const vb = e.svg.match(/viewBox="([^"]+)"/)?.[1];
    assert(vb, e.info + " missing viewBox");
    assert.equal(`${x} ${y} ${width} ${height}`, vb, e.info + " sheet viewBox differs");

    const [okStatic, svgOut] = compile(e.source, "default", w, h, fence);
    assert.equal(okStatic, "ok", e.info + " default");
    assert.equal(svgOut, e.svg, e.info + " svg differs");

    const [okEmb, embOut] = compile(e.source, "embedded-css", w, h, fence);
    assert.equal(okEmb, "ok", e.info + " embedded-css");
    assert.equal(embOut, e.embedded, e.info + " embedded differs");
  }
  console.log(examples.length, "browser examples match TypeScript across all modes");
}
