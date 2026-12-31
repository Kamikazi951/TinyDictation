"""Collects the licence texts of every library in the program into THIRD-PARTY-LICENSES.txt. Run after changing Cargo.lock.
With "deck" as its argument it does the same for the Stream Deck plugin."""
import json, pathlib, re, subprocess, sys
root = pathlib.Path(__file__).parent.parent
deck = sys.argv[1:] == ["deck"]
package = "tinydictation-deck" if deck else "tinydictation"
run = lambda *a: subprocess.run(["cargo", *a], cwd=root, check=True, capture_output=True, encoding="utf8").stdout
used = set(re.findall(r"^(\S+) v(\S+)", run("tree", "-p", package, "-e", "normal", "--prefix", "none", "--target", "x86_64-pc-windows-msvc"), re.M))
texts, bare = {}, []
for p in json.loads(run("metadata", "--format-version", "1", "--locked"))["packages"]:
    name, folder = f'{p["name"]} {p["version"]}', pathlib.Path(p["manifest_path"]).parent
    if (p["name"], p["version"]) not in used or p["source"] is None and "vendor" not in folder.parts: continue
    files = [f for f in sorted(folder.rglob("*")) if f.is_file() and (re.match(r"(licen[cs]e|copying|copyright|notice|unlicense)", f.name, re.I) and f.suffix.lower() in ("", ".txt", ".md", ".html") or re.match(r"licen[cs]e-", f.name, re.I))]
    if not files: bare.append(f'{name}: {p["license"]}. {", ".join(p["authors"]) or "Authors"}: {p["repository"]}')
    for f in files: texts.setdefault("\n".join(l.rstrip() for l in f.read_text("utf8", "replace").strip().splitlines()), set()).add(name)
out = [f"Licence texts of the libraries inside TinyDictation{chr(39) + 's Stream Deck plugin' if deck else ''}. The list with links is in THIRD-PARTY.md.", "It also contains the Rust standard library, (c) The Rust Project contributors, MIT OR Apache-2.0.", "",
       "These packages name their licence but bring no text of it; the standard texts are below:", *["  " + b for b in bare]]
for t, names in sorted(texts.items(), key=lambda x: sorted(x[1])): out += ["", "=" * 100, ", ".join(sorted(names)), "=" * 100, "", t]
(root / ("deck/plugin" if deck else "") / "THIRD-PARTY-LICENSES.txt").write_text("\n".join(out) + "\n", "utf8", newline="\n")
print(len(used), "libraries,", len(texts), "texts,", len(bare), "without a text:", *bare, sep="\n")
