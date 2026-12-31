"""Compare two sets of release CLIs, including startup, parsing and topology checks.

Run with two directories, each containing schemd-kicad and schemd-spice.
Both stdout and diagnostics must match across builds and repetitions.
"""
from argparse import ArgumentParser
from pathlib import Path
from statistics import median
from subprocess import run
from time import perf_counter


def sheet(n, columns=1000):
    parts = ['''(kicad_sch (lib_symbols (symbol "Device:R" (symbol "R_1_1"
        (pin passive line (at -5 0 0) (name "~") (number "1"))
        (pin passive line (at 5 0 180) (name "~") (number "2")))))''']
    for i in range(n):
        x, y = 20 * (i % columns), 20 * (i // columns)
        parts.append(f'(symbol (lib_id "Device:R") (at {x} {y}) '
                     f'(property "Reference" "R{i}") (property "Value" "10k"))')
        if i % 2:
            parts.append(f'(wire (pts (xy {x-15} {y}) (xy {x-5} {y})))')
    return '\n'.join(parts) + ')'


def deck(n, collisions=False):
    lines = ['* resistor pairs']
    for i in range(n):
        # Distinct hierarchical names that sanitize to the same schemd ID.
        ref = ''.join('a' + '._:/'[i >> (2*j) & 3] for j in range(7)) + 'b' if collisions else str(i)
        left, right = (f'link{i//2}', f'b{i}') if i % 2 else (f'a{i}', f'link{i//2}')
        lines.append(f'R{ref} {left} {right} 10k')
    return '\n'.join(lines) + '\n.end\n'


def drawing(n, collisions=False):
    lines = []
    for i in range(n):
        # Case-sensitive schemd references collide under SPICE case folding.
        ref = ''.join('aA'[i >> j & 1] for j in range(15)) if collisions else str(i)
        x, y = 100 + (i % 1000)*160, 100 + (i // 1000)*160
        lines.append(f'resistor:R{ref} "10k" at ({x},{y}) #amber')
        if i:
            lines.append(f'R{prev}.out -> R{ref}.in #blue [ortho]')
        prev = ref
    return '\n'.join(lines)


def cases(large, stress):
    yield 'kicad', 'import', 'pairs', sheet(1000)
    yield 'spice', 'import', 'pairs', deck(1000)
    yield 'kicad', 'export-netlist', 'chain', drawing(1000)
    yield 'spice', 'export', 'chain', drawing(1000)
    if large:
        yield 'kicad', 'import', 'large sheet', sheet(32000)
        yield 'spice', 'import', 'hierarchical IDs', deck(4000, True)
        yield 'spice', 'export', 'case variants', drawing(8000, True)

    if stress:
        yield 'kicad', 'import', '96k sheet', sheet(96000, 4000)
        yield 'spice', 'import', '6k hierarchical IDs', deck(6000, True)
        yield 'spice', 'export', '16k case variants', drawing(16000, True)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('before', type=Path)
    parser.add_argument('after', type=Path)
    parser.add_argument('--runs', type=int, default=5)
    parser.add_argument('--large', action='store_true')
    parser.add_argument('--stress', action='store_true', help='include multi-second scaling cases')
    args = parser.parse_args()
    if args.runs < 1:
        parser.error('--runs must be positive')
    for root in (args.before, args.after):
        for kind in ('kicad', 'spice'):
            run([root.resolve() / ('schemd-' + kind), '--version'], check=True, capture_output=True)
    for kind, command, label, source in cases(args.large, args.stress):
        data = source.encode()
        baseline = None
        times = [[], []]
        for _ in range(args.runs):
            for idx, root in enumerate((args.before, args.after)):
                binary = root.resolve() / ('schemd-' + kind)
                start = perf_counter()
                p = run([binary, command], input=data, capture_output=True)
                times[idx].append(1000 * (perf_counter() - start))
                if p.returncode:
                    raise SystemExit(p.stderr.decode()[:500])
                if baseline is None:
                    baseline = p.stdout, p.stderr
                if baseline != (p.stdout, p.stderr):
                    raise SystemExit(f'Output mismatch: {kind} {command} {label}')
        old, new = map(median, times)
        print(f'{kind} {command} {label}: {old:.2f} -> {new:.2f} ms ({old/new:.2f}x)', flush=True)


if __name__ == '__main__':
    main()
