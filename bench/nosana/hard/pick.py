"""pick.py ALL RANGES K N: the untested mutants (RANGES, indices into ALL), split
into N even chunks; prints chunk K as cargo-mutants examine_re lines for
.cargo/mutants.toml, each name anchored and escaped."""
import sys
allm = [l.rstrip("\n") for l in open(sys.argv[1])]
rest = []
for part in sys.argv[2].split(","):
    lo, _, hi = part.partition("-")
    rest += range(int(lo), int(hi or lo) + 1)
k, n = int(sys.argv[3]), int(sys.argv[4])
size = -(-len(rest) // n)
chunk = rest[k * size:(k + 1) * size]
meta = set("\\.+*?()|[]{}^$#&-~")
esc = lambda s: "".join("\\" + c if c in meta else c for c in s)
print("examine_re = [")
for i in chunk:
    print('  "^' + esc(allm[i]).replace("\\", "\\\\").replace('"', '\\"') + '$",')
print("]")
print(f"# {len(chunk)} mutants, {chunk[0]}..{chunk[-1]}", file=sys.stderr)
