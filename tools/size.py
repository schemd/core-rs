"""Report source and distribution costs independently from the CLI binary."""
from pathlib import Path
import tarfile
import json
import subprocess

manifest = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--no-deps", "--format-version", "1"]
))["packages"][0]
package = Path("target/package") / f"{manifest['name']}-{manifest['version']}.crate"
with tarfile.open(package) as archive:
    total = sum(member.size for member in archive)
print(f"crate {package.stat().st_size:,} bytes compressed, {total:,} unpacked")
print(f"CLI {Path('target/small/schemd').stat().st_size:,} bytes")
if total >= 460 * 1024:
    raise SystemExit("unpacked crate reaches 460 KiB")
if package.stat().st_size >= 115 * 1024:
    raise SystemExit("compressed crate reaches 115 KiB")
