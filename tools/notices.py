"""Writes THIRD-PARTY-NOTICES.txt: the licences of the libraries inside the Windows programs, from
the sources cargo has. python tools/notices.py (after `cargo fetch`)."""
import glob, os, subprocess

HOME = os.environ.get("CARGO_HOME") or os.path.expanduser("~/.cargo")
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def crates():
    out = subprocess.run(
        ["cargo", "tree", "--locked", "--target", "x86_64-pc-windows-msvc", "-e", "normal,no-proc-macro",
         "--prefix", "none", "-f", "{p}|{l}|{r}", "-p", "reborn-app", "-p", "reborn-cli"],
        cwd=ROOT, capture_output=True, text=True, check=True).stdout
    for l in sorted({l.replace(" (*)", "") for l in out.splitlines() if l}):
        name, lic, repo = l.split("|")
        n, v = name.split()[:2]
        if not n.startswith("reborn-"):
            yield n, v[1:], lic, repo


def wanted(d, lic):
    """MIT where a library offers it, else what it has; always extra notices of code inside it."""
    f = sorted(p for p in glob.glob(d + "/*") if os.path.isfile(p)
               and any(k in os.path.basename(p).upper() for k in ("LICENSE", "COPYING", "NOTICE")) and not p.endswith(".spdx"))
    mit = [p for p in f if "MIT" in os.path.basename(p).upper()]
    extra = [p for p in f if any(k in os.path.basename(p).upper() for k in ("THIRD", "UNICODE", "NOTICE", "LIBM"))]
    if "AND" in lic or not mit or set(mit) <= set(extra):
        return [p for p in f if not (mit and "APACHE" in p.upper() and "OR" in lic)]
    return sorted(set(mit) | set(extra))


def main():
    texts = {}
    for n, v, lic, repo in crates():
        d = glob.glob(f"{HOME}/registry/src/*/{n}-{v}")
        files = wanted(d[0], lic) if d else []
        if not files:
            raise SystemExit(f"no licence text for {n} {v}")
        for p in files:
            t = "\n".join(l.rstrip() for l in open(p, encoding="utf-8", errors="replace").read().strip().splitlines())
            texts.setdefault(t, []).append(f"{n} {v} ({lic})  {repo}")
    rule = "=" * 80
    parts = ["Bryce Reborn contains the open-source libraries below. Each belongs to its authors and is used\n"
             "under the licence printed with it. The Rust standard library (MIT OR Apache-2.0,\n"
             "https://github.com/rust-lang/rust, copyright The Rust Project Contributors) is in it too."]
    for t, who in sorted(texts.items(), key=lambda x: x[1]):
        parts.append("\n".join(sorted(set(who))) + "\n" + "-" * 80 + "\n" + t)
    with open(os.path.join(ROOT, "THIRD-PARTY-NOTICES.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write(f"\n\n{rule}\n".join(parts) + "\n")
    print(len(texts), "licence texts")


if __name__ == "__main__":
    main()
