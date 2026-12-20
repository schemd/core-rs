"""Validate every contract example as XML. Optionally smoke-test a docs directory."""
import hashlib
import json
import pathlib
import re
import subprocess
import sys
import xml.etree.ElementTree as ET

binary = sys.argv[1]
raw = pathlib.Path("tests/contract.json").read_bytes()
digest = hashlib.sha256(raw).hexdigest()
assert digest in pathlib.Path("src/generated.rs").read_text()
contract = json.loads(raw)


def compile_svg(source, info="schemd"):
    p = subprocess.run([binary, "--fence", info], input=source.encode(),
                       capture_output=True, check=False)
    if p.returncode:
        raise ValueError(p.stderr.decode().strip())
    root = ET.fromstring(p.stdout)
    assert root.tag == "{http://www.w3.org/2000/svg}svg"
    assert all("script" not in e.tag.lower().split("}")[-1] for e in root)
    assert b">VAL<" not in p.stdout


count = 0
for kind, examples in contract["terminals"]["byKind"].items():
    for case in examples:
        options = " ".join(f'{k}="{v}"' for k, v in case["options"].items())
        tail = f" [{options}]" if options else ""
        compile_svg(f'{kind}:X "A <&> Ω" at (0,0) #blue{tail}')
        count += 1
print(f"{count} SVG examples verified")
if len(sys.argv) > 2:
    total, failures = 0, 0
    for path in sorted(pathlib.Path(sys.argv[2]).glob("*.md")):
        for m in re.finditer(r"^```(schemd\b[^\n]*)\n(.*?)^```", path.read_text(), re.M | re.S):
            total += 1
            try:
                compile_svg(m[2], m[1])
            except ValueError as error:
                print(path.name, m[1], error)
                failures += 1
    print(f"{total - failures}/{total} documentation examples compiled")
    sys.exit(bool(failures))
