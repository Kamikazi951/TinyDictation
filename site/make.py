"""Makes the web page (docs/) and the README of every language (docs/readme/) from words/*.txt. Run it after a text changes: python site/make.py"""
import html, re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASE, REPO = "https://kamikazi951.github.io/TinyDictation/", "https://github.com/Kamikazi951/TinyDictation"
GET = REPO + "/releases/latest/download/TinyDictation-Setup.exe"
# Each between two marks that keep "2.9 MB" in this order inside Arabic, and on one line.
SIZES = {"{size}": "\u20662.9\u00a0MB\u2069", "{idle}": "\u20662.3\u00a0MB\u2069", "{busy}": "\u206683\u00a0MB\u2069"}
RTL = {"ar", "fa", "ur", "he", "ckb"}
# docs/soft.woff2 has every letter of these; the others keep the font of Windows, so that no title mixes two.
SOFT = {"af", "da", "de", "en", "es", "et", "fi", "fr", "id", "is", "it", "ms", "nl", "nn", "no", "pt", "sq", "sv", "uz"}


def read(file):
    lines = file.read_text("utf-8").splitlines()
    return dict(l.split("=", 1) for l in lines if "=" in l and not l.startswith("#"))


words = {f.stem: read(f) for f in (ROOT / "words").glob("*.txt")}
for w in words.values():
    # While the shortcut is held, Esc would open Windows' Task Manager.
    assert "Esc" in w["web.keys_escape"]
    w["web.keys_escape"] = w["web.keys_escape"].replace("Esc", "\u2066Esc / Ctrl+Shift+Backspace\u2069", 1)
order = sorted(words, key=lambda c: words[c]["name"].lower())
order.remove("en")
order.insert(0, "en")
# What can be spoken, by its own name, and the code of its first kind.
spoken, seen = {}, set()
for code, name, own in re.findall(r'Lang \{ code: "([^"]+)", name: "([^" ]+)[^"]*", own: "([^"]+)"', (ROOT / "core/src/langs.rs").read_text("utf-8")):
    if name not in seen:
        spoken[own.split(" (")[0]] = code
    seen.add(name)


def filled(text):
    for place, value in SIZES.items():
        text = text.replace(place, value)
    text = re.sub(r"(?<![\d.])(\d+) MB(?!\u2069)", "\u2066\\1\u00a0MB\u2069", text)
    assert "{" not in text, text
    return text


def url(code):
    return BASE if code == "en" else f"{BASE}{code}/"


def page(code):
    w = words[code]
    text = {k[4:]: html.escape(filled(v)) for k, v in w.items() if k.startswith("web.")}
    text["code_link"] = text.pop("code")
    text["install_3"] = text["install_3"].replace("Ctrl+Shift+Space", '<kbd dir="ltr">Ctrl+Shift+Space</kbd>')
    # A line breaks between the sentences first.
    text["headline"] = " ".join(f"<span>{s.strip()}</span>" for s in re.findall(r"[^.。।۔։።]+[.。।۔։።]*", text["headline"]) if s.strip())
    mine = {"nn": "no"}.get(code, code.split("-")[0])
    text |= {
        "code": code, "dir": "rtl" if code in RTL else "ltr", "display": html.escape(w["display"]), "soft": " class=soft" if code in SOFT else "", "up": "" if code == "en" else "../",
        "url": url(code), "base": BASE, "repo": REPO, "get": GET,
        "alternates": "\n".join(f'<link rel="alternate" hreflang="{c}" href="{url(c)}">' for c in order) + f'\n<link rel="alternate" hreflang="x-default" href="{BASE}">',
        "options": "".join(f'<option value="{c}"{" selected" if c == code else ""}>{html.escape(words[c]["name"])}</option>' for c in order),
        "wall": "".join(f'<li dir="auto"{" class=yours" if name.lower() == w["name"].split(" (")[0].lower() or c.split("-")[0] == mine and mine not in ("zh", "ku") else ""}>{html.escape(name)}</li> ' for name, c in spoken.items()),
    }
    out = re.sub(r"\[\[(\w+)\]\]", lambda m: text[m[1]], (ROOT / "site/page.html").read_text("utf-8"))
    file = ROOT / "docs" / ("" if code == "en" else code) / "index.html"
    file.parent.mkdir(exist_ok=True)
    file.write_text(out, "utf-8", newline="\n")


def links(to, me=""):
    return " · ".join(f"<b>{words[c]['name']}</b>" if c == me else f'<a href="{to(c)}">{words[c]["name"]}</a>' for c in order)


def readme(code):
    w = {k[4:]: filled(v) for k, v in words[code].items() if k.startswith("web.")}
    side = "rtl" if code in RTL else "ltr"
    parts = [
        f'<div dir="{side}">', f'<p align="center"><img src="../icon.png" width="112" alt=""></p>\n<h1 align="center">TinyDictation</h1>\n<p align="center"><b>{w["headline"]}</b><br>\n{w["intro"]}</p>',
        f'<p align="center"><a href="{GET}"><b>{w["download"]}</b></a> · <a href="{url(code)}">\u2066{url(code)[8:]}\u2069</a><br>\n{w["free"]}</p>',
        '<p align="center"><img src="../screens/1-demo.gif" width="880" alt=""></p>',
        f'<details><summary>{words[code]["display"]}</summary>\n\n{links(lambda c: "../../README.md" if c == "en" else f"README.{c}.md", code)}\n\n</details>',
        *(f"## {w[k + '_title']}\n\n{w[k]}" for k in ("live", "languages", "private", "light", "small")),
        f"## {w['keys_title']}\n\n" + "\n".join(f"- {w['keys_' + k]}" for k in ("hold", "tap", "click", "escape")),
        f"## {w['install_title']}\n\n1. {w['install_1']} [{w['download']}]({GET})\n2. {w['install_2']}\n3. {w['install_3']}",
        w["warning"], f"{w['system']} {w['early']} [{w['report']}]({REPO}/issues)", w["credit"], f"[{w['full']}](../../README.md)", "</div>",
    ]
    (ROOT / f"docs/readme/README.{code}.md").write_text("\n\n".join(parts) + "\n", "utf-8", newline="\n")


for c in words:
    page(c)
    if c != "en":
        readme(c)
# The list of languages in the main README.
main = ROOT / "README.md"
new = re.sub(r"(<!-- languages -->).*?(<!-- /languages -->)", lambda m: f"{m[1]}\n<p align=\"center\">{links(lambda c: f'docs/readme/README.{c}.md', 'en')}</p>\n{m[2]}", main.read_text("utf-8"), flags=re.S)
assert "<!-- languages -->" in new
main.write_text(new, "utf-8", newline="\n")
print(len(words), "languages")
