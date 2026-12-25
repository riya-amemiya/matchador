import subprocess
import sys

base, head, rounds = sys.argv[1], sys.argv[2], int(sys.argv[3])


def number(token):
    return float(token.removesuffix("ns").removesuffix("us"))


def parse(text):
    rows = {}
    section = None
    for line in text.splitlines():
        tokens = line.split()
        if not tokens:
            continue
        if tokens[0] == "pattern":
            section = "find"
        elif tokens[:2] == ["set", "matched"]:
            section = "set"
        elif tokens[:2] == ["in", "turn"]:
            section = "turn"
        elif section == "find":
            name = " ".join(tokens[:-6]).replace("|", "\\|")
            rows[f"`` {name} `` find_iter MiB/s"] = (tokens[-5], tokens[-4], True)
            rows[f"`` {name} `` Regex::new us"] = (tokens[-2], tokens[-1], False)
        elif section == "set":
            name = " ".join(tokens[:-9])
            rows[f"{name} is_match ns"] = (tokens[-8], tokens[-7], False)
            rows[f"{name} matches ns"] = (tokens[-5], tokens[-4], False)
            rows[f"{name} build us"] = (tokens[-2], tokens[-1], False)
        elif section == "turn":
            rows[f"in turn {tokens[0]} x{tokens[1]} ns"] = (tokens[-3], tokens[-2], False)
    return rows


def keep(best, key, side, value, up):
    row = best.setdefault(key, {})
    row[side] = (max if up else min)(value, row.get(side, value))


def show(value):
    return "-" if value is None else f"{value:.1f}"


def speed(old, new, up):
    if old is None or new is None:
        return "-"
    return f"{(new / old if up else old / new):.2f}"


best = {}
higher = {}
for turn in range(rounds):
    sides = [("base", base), ("head", head)]
    if turn % 2:
        sides.reverse()
    for side, path in sides:
        out = subprocess.run([path], check=True, capture_output=True, text=True).stdout
        for key, (ours, theirs, up) in parse(out).items():
            higher[key] = up
            keep(best, key, side, number(ours), up)
            keep(best, key, "regex", number(theirs), up)

print(f"Best of {rounds} runs of each side, run in turn. Speed above 1 means the head is faster.")
print()
print("| Row | base | head | Speed | `regex` | Speed against `regex` |")
print("| --- | ---: | ---: | ---: | ---: | ---: |")
for key, up in higher.items():
    old, new, other = (best[key].get(side) for side in ("base", "head", "regex"))
    print(
        f"| {key} | {show(old)} | {show(new)} | {speed(old, new, up)} "
        f"| {show(other)} | {speed(other, new, up)} |"
    )
