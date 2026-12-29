import json, os, pathlib, re, shutil, subprocess, sys, tomllib

HERE = pathlib.Path(__file__).resolve().parent
ODIST = pathlib.Path(os.environ.get("ODIST", HERE.parent / "scribe-rust")).resolve()
OUT = HERE / "public"
ZOLA = "0.23.6"


def write(name, text):
    file = HERE / name
    file.parent.mkdir(exist_ok=True)
    file.write_text(text, encoding="utf-8", newline="\n")

def channel(value):
    value /= 255
    return value / 12.92 if value <= 0.04045 else ((value + 0.055) / 1.055) ** 2.4

def parts(color):
    return [color >> 16, color >> 8 & 255, color & 255]

def light(color):
    r, g, b = map(channel, parts(color))
    return 0.2126 * r + 0.7152 * g + 0.0722 * b

def contrast(a, b):
    a, b = sorted((light(a), light(b)))
    return (b + 0.05) / (a + 0.05)

def readable(color, ink, grounds):
    for step in range(21):
        mixed = [round(c + (i - c) * step / 20) for c, i in zip(parts(color), parts(ink))]
        mixed = mixed[0] << 16 | mixed[1] << 8 | mixed[2]
        if all(contrast(mixed, ground) >= 4.6 for ground in grounds):
            return mixed
    return ink

SCHEMES, css = [], []
HUES = {"light": {"text": 0x2B7A3D, "number": 0xA8500A, "name": 0x7A3FB0}, "dark": {"text": 0x93CF9A, "number": 0xF0AE75, "name": 0xCBA6F0}}
source = (ODIST / "crates/odist-app/src/theme/palettes.rs").read_text(encoding="utf-8")
for block in source.split("    Palette {")[1:]:
    key, label = re.search(r'id: "([^"]+)"', block)[1], re.search(r'label: "([^"]+)"', block)[1]
    dots = {}
    for mode in ("light", "dark"):
        shades = {k: int(v, 16) for k, v in re.findall(r"(\w+): 0x([0-9a-f]{6})", block.split(mode + ": Shades {")[1].split("}")[0])}
        ink = shades["text"]
        desk = shades["desk"] if contrast(ink, shades["desk"]) >= 7 else shades["background"]
        grounds = [desk, shades["paper"], shades["surface"]]
        names = {"bar": shades["surface"], "desk": desk, "paper": shades["paper"], "ink": ink, "soft": readable(shades["muted"], ink, grounds), "line": shades["border"], "accent": shades["accent"], "link": readable(shades["accent"], ink, grounds), "on": shades["accent_text"], "pick": shades["pressed"]}
        names |= {f"code-{k}": readable(v, ink, [shades["surface"]]) for k, v in HUES[mode].items()}
        css.append(f'[data-scheme={key}][data-mode={mode}]{{color-scheme:{mode};' + ";".join(f"--{k}:#{v:06x}" for k, v in names.items()) + "}")
        dots[mode] = (f'#{shades["surface"]:06x}', f'#{shades["accent"]:06x}')
    SCHEMES.append({"id": key, "label": label, **dots})
    for mode in ("light", "dark"):
        assert (HERE / f"static/img/schemes/{key}-{mode}.webp").is_file(), key
write("static/schemes.css", "\n".join(css) + "\n")
write("data/schemes.json", json.dumps(SCHEMES, ensure_ascii=False))

logo = (ODIST / ".github/logo-black.svg").read_text(encoding="utf-8").replace("#000000", "currentColor")
assert "currentColor" in logo
write("data/logo.svg", logo.replace("<svg ", '<svg class="logo" role="img" aria-label="Odist" ', 1).strip())


def plain(text):
    parts = re.split(r"(```.*?```|`[^`\n]*`)", text, flags=re.S)
    return "".join(part if index % 2 else part.replace("<", "&lt;") for index, part in enumerate(parts))


def add_page(name, file, facts, title=None):
    first, text = file.read_text(encoding="utf-8").split("\n", 1)
    assert first.startswith("# "), file
    head = {"title": title or first[2:], "template": "reading.html", **facts}
    lines = [f"{key} = {json.dumps(value, ensure_ascii=False)}" for key, value in head.items()]
    write(name, "+++\n" + "\n".join(lines) + "\n+++\n" + plain(text))


changes = {"description": "What is new in each version of Odist.", "aliases": ["changes.html"]}
add_page("content/changes.md", ODIST / "CHANGELOG.md", changes, "What's new")
signing = {"description": "Who approves the signed files of Odist, what Odist sends over the internet, and how to remove it."}
add_page("content/code-signing-policy.md", ODIST / "CODE_SIGNING_POLICY.md", signing)
pages = tomllib.loads((HERE / "docs.toml").read_text(encoding="utf-8"))["page"]
assert {page["file"] for page in pages} == {file.name for file in (ODIST / "docs").glob("*.md")}
for weight, page in enumerate(pages, 1):
    file = page.pop("file")
    add_page(f"content/docs/{file}", ODIST / "docs" / file, {"weight": weight, **page})

front = (HERE / "content/_index.md").read_text(encoding="utf-8")
tagline = re.search(r'^description = "([^"]+)"$', front, re.M)[1]
assert tagline in (ODIST / "README.md").read_text(encoding="utf-8")

zola = shutil.which("zola")
assert zola, f"Zola {ZOLA} is needed: https://github.com/getzola/zola/releases"
if sys.argv[1:] == ["serve"]:
    sys.exit(subprocess.call([zola, "--root", HERE, "serve"]))
subprocess.run([zola, "--root", HERE, "build"], check=True)

for page in OUT.rglob("*.html"):
    text = page.read_text(encoding="utf-8")
    for link in re.findall(r'(?:src|href)="(img/[^"]+)"', text):
        assert (page.parent / link).is_file(), (page, link)
    for link in re.findall(r'href="#([^"]+)"', text):
        assert re.search(rf'id="?{re.escape(link)}["\s>]', text), (page, link)
