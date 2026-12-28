import html, json, pathlib, re, shutil
HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parent
OUT = REPO / "target/website"
shutil.copytree(HERE, OUT, dirs_exist_ok=True, ignore=shutil.ignore_patterns("build.py", "extensions.md"))
GITHUB = "https://github.com/superarsenic/odist"
LATEST = GITHUB + "/releases/latest/download/"
logo = (REPO / ".github/logo-black.svg").read_text(encoding="utf-8").replace("#000000", "currentColor")
assert "currentColor" in logo
logo = logo.replace("<svg ", '<svg class="logo" role="img" aria-label="Odist" ', 1).strip()

def inline(text):
    text = html.escape(text, quote=False)
    text = re.sub(r"`([^`]+)`", r"<code>\1</code>", text)
    text = re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", text)
    return re.sub(r"\[([^\]]+)\]\(([^)]+)\)", r'<a href="\2">\1</a>', text)

STRING = r'"(?:[^"\\\n]|\\.)*"'
NUMBER = r"\b\d+(?:\.\d+)?\b"
LUA_WORDS = "and break do else elseif end for function if in local nil not or repeat return then true false until while"
PYTHON_WORDS = "and as assert def else False for from if import in None not or return True while with"
CODE = {
    "json": [("name", STRING + r"(?=\s*:)"), ("text", STRING), ("number", NUMBER)],
    "lua": [("text", STRING), ("mixed", r"`[^`]*`"), ("word", r"\b(?:" + LUA_WORDS.replace(" ", "|") + r")\b"), ("number", NUMBER), ("name", r"\b(?:odist|table|string|math)\.\w+(?=\()|\b\w+(?=\()")],
    "python": [("text", STRING), ("word", r"\b(?:" + PYTHON_WORDS.replace(" ", "|") + r")\b"), ("number", NUMBER), ("name", r"\b\w+(?=\()")],
}

def mark(kind, text):
    return f'<span class="{kind}">{html.escape(text, quote=False)}</span>'

def highlight(code, language):
    rules, out, end = CODE[language], [], 0
    for found in re.finditer("|".join(f"(?P<{kind}>{rule})" for kind, rule in rules), code):
        out.append(html.escape(code[end:found.start()], quote=False))
        if found.lastgroup == "mixed":
            for part in re.split(r"(\{[^}]*\})", found[0]):
                out.append("{" + highlight(part[1:-1], language) + "}" if part.startswith("{") else mark("text", part) if part else "")
        else:
            out.append(mark(found.lastgroup, found[0]))
        end = found.end()
    return "".join(out) + html.escape(code[end:], quote=False)

def slug(text):
    return re.sub(r"[^a-z0-9]+", "-", re.sub(r"[`*]", "", text).lower()).strip("-")

def markdown(text):
    out, heads, lines, i = [], [], text.splitlines(), 0
    while i < len(lines):
        line = lines[i]
        if line.startswith("```"):
            language = line[3:]; i += 1; code = []
            while not lines[i].startswith("```"):
                code.append(lines[i]); i += 1
            out.append("<pre tabindex=\"0\"><code>" + highlight("\n".join(code), language) + "</code></pre>")
        elif m := re.match(r"(#{2,3}) (.+)", line):
            level, title = len(m[1]), m[2]
            heads.append((level, title))
            out.append(f'<h{level} id="{slug(title)}">{inline(title)}</h{level}>')
        elif line.startswith("|"):
            rows = []
            while i < len(lines) and lines[i].startswith("|"):
                rows.append([c.strip() for c in lines[i].strip("|").split(" | ")] if " | " in lines[i] else [c.strip() for c in lines[i].strip("|").split("|")]); i += 1
            i -= 1
            head, body = rows[0], rows[2:]
            out.append('<div class="wide"><table><thead><tr>' + "".join(f"<th>{inline(c)}</th>" for c in head) + "</tr></thead><tbody>" + "".join("<tr>" + "".join(f"<td>{inline(c)}</td>" for c in r) + "</tr>" for r in body) + "</tbody></table></div>")
        elif re.match(r"(- |\d+\. )", line):
            tag = "ul" if line.startswith("- ") else "ol"; items = []
            while i < len(lines) and re.match(r"(- |\d+\. )", lines[i]):
                items.append("<li>" + inline(re.sub(r"^(- |\d+\. )", "", lines[i])) + "</li>"); i += 1
            i -= 1
            out.append(f"<{tag}>" + "".join(items) + f"</{tag}>")
        elif line.strip():
            out.append(f"<p>{inline(line)}</p>")
        i += 1
    return "\n".join(out), heads

def page(name, title, text, body, here):
    links = [("index.html#download", "Download", ""), ("index.html#gallery", "Gallery", ""), ("extensions.html", "Extension guide", "extensions"), ("changes.html", "What's new", "changes"), (GITHUB, "GitHub", "")]
    nav = "".join(f'<a href="{a}"' + (' aria-current="page"' if k and k == here else "") + f">{t}</a>" for a, t, k in links)
    (OUT / name).write_text(f'''<!DOCTYPE html>
<html lang="en" data-scheme="odist" data-mode="light">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<meta name="description" content="{html.escape(text)}">
<link rel="icon" href="img/icon.svg" type="image/svg+xml">
<link rel="stylesheet" href="schemes.css">
<link rel="stylesheet" href="style.css">
<script src="scheme.js"></script>
</head>
<body>
<header class="bar"><a class="home" href="index.html">{logo}</a><nav aria-label="Pages">{nav}</nav></header>
{body}
<footer><p>Odist is free software under the <a href="{GITHUB}/blob/main/LICENSE">GNU GPL, version 3 or later</a>. <a href="{GITHUB}/issues">Report a problem</a></p></footer>
<script src="page.js"></script>
</body>
</html>
''', encoding="utf-8", newline="\n")

FILES = [("windows-x86", "Windows 11", "Intel or AMD", "odist-windows-x86_64.exe"), ("windows-arm", "Windows 11", "ARM", "odist-windows-arm64.exe"), ("mac-arm", "macOS", "Apple silicon", "Odist-macos-arm64.zip"), ("mac-x86", "macOS", "Intel", "Odist-macos-x86_64.zip"), ("linux", "Linux", "x86-64, glibc 2.36 or newer", "odist-linux-x86_64")]
rows = "".join(f'<tr data-system="{k}"><td>{s}</td><td>{p}</td><td><a href="{LATEST}{f}">{f}</a></td></tr>' for k, s, p, f in FILES)
tagline = "A fast, keyboard-driven structured document editor built for writers, students, ttrpg designers and keyboard-centric power users."
assert tagline in (REPO / "README.md").read_text(encoding="utf-8")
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
source = (REPO / "crates/odist-app/src/theme/palettes.rs").read_text(encoding="utf-8")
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
    SCHEMES.append((key, label, dots))
script = (HERE / "scheme.js").read_text(encoding="utf-8")
assert "SCHEMES" in script
(OUT / "scheme.js").write_text(script.replace("SCHEMES", json.dumps([key for key, _, _ in SCHEMES])), encoding="utf-8", newline="\n")
for key, _, _ in SCHEMES:
    for mode in ("light", "dark"):
        assert (HERE / f"img/schemes/{key}-{mode}.webp").is_file(), key
(OUT / "schemes.css").write_text("\n".join(css) + "\n", encoding="utf-8", newline="\n")
FIRST = ["odist", "steelblue", "sapphire", "naysayer"]
buttons = {k: f'<button type="button" id="scheme-{k}" data-pick="{k}" style="--ll:{d["light"][0]};--la:{d["light"][1]};--dl:{d["dark"][0]};--da:{d["dark"][1]}"><i></i>{t}</button>' for k, t, d in SCHEMES}
first = "".join(buttons[k] for k in FIRST)
more = "".join(b for k, b in buttons.items() if k not in FIRST)
modes = "".join(f'<button type="button" id="mode-{k}" data-turn="{k}">{t}</button>' for k, t in (("light", "Light"), ("dark", "Dark")))
GALLERY = [("columns", "Pages and columns", "Naysayer"), ("tables", "Table styles", "Odist"), ("pages", "Page settings", "Odist"), ("facing", "Facing pages", "Sapphire with metallic colours"), ("palette", "Command palette", "Rosé Pine"), ("search", "Search in all chapters", "Steel Blue"), ("changes", "Comments and tracked changes", "Everforest"), ("revisions", "Revisions", "Kanagawa"), ("split", "Two chapters side by side", "Nord"), ("hints", "Vim mode with key hints", "Gruvbox"), ("contents", "Table of contents of a project", "Solarized"), ("keys", "Key bindings", "Catppuccin"), ("export", "Export", "Odist"), ("preferences", "Preferences", "Oxocarbon"), ("free", "Distraction-free mode", "Vague")]
gallery = "".join(f'<a href="img/gallery/{k}.webp"><img src="img/gallery/{k}-small.webp" width="800" height="500" loading="lazy" alt=""><b>{t}</b><span>{c}</span></a>' for k, t, c in GALLERY)
page("index.html", "Odist", tagline, f'''<main class="front">
<section class="top"><div><h1>A quiet document editor</h1><p class="lead">Odist is a{tagline[1:]} It stays out of your way and lets you work just the way you want.</p></div>
<div class="get"><a class="button" id="get" href="#download">Download</a><p id="version">Windows, macOS and Linux</p></div></section>
<div class="looks"><div class="modes" role="group" aria-label="Light or dark">{modes}</div>
<div class="schemes" role="group" aria-label="Colour scheme">{first}<details id="more"><summary>More themes</summary><div>{more}</div></details></div></div>
<div class="shots"><img id="shot" width="2400" height="1306" alt="A chapter with a table, the list of chapters and the table settings"><noscript><img src="img/schemes/odist-light.webp" width="2400" height="1306" alt="A chapter with a table, the list of chapters and the table settings"></noscript></div>
<section id="download"><h2>Download</h2>
<div class="wide"><table class="files"><thead><tr><th>System</th><th>Processor</th><th>File</th></tr></thead><tbody>{rows}</tbody></table></div>
<div class="notes"><div><h3>Starting it</h3><p>Odist is one file and needs no installation. On Linux, make it executable first: <code>chmod +x odist-linux-x86_64</code></p></div>
<div><h3>Warnings</h3><p>The files have no certificate from Microsoft or Apple yet, so Windows and macOS warn about them when you open them for the first time.</p>
<p><strong>macOS:</strong> click <b>Done</b>. Open <b>System Settings</b>, then <b>Privacy &amp; Security</b>. Scroll down to <b>Security</b> and click <b>Open Anyway</b> beside the message about Odist.</p>
<p><strong>Windows:</strong> click <b>More info</b>, then <b>Run anyway</b>.</p>
<p>These are test versions. Keep a backup of your work.</p></div>
<div><h3>Older versions</h3><p>All versions are on the <a href="{GITHUB}/releases">releases page</a>.</p></div></div></section>
<section id="gallery"><h2>Gallery</h2><div class="gallery">{gallery}</div></section>
<dialog id="large" aria-label="Large picture"><figure><img id="picture" alt=""><figcaption><span id="caption"></span><button type="button" id="before">Previous</button><button type="button" id="after">Next</button><button type="button" id="close">Close</button></figcaption></figure></dialog>
</main>''', "")

for name, source, title, text, key in [("extensions.html", HERE / "extensions.md", "Odist extension guide", "How to write an extension for Odist in Lua, with every function of the API.", "extensions"), ("changes.html", REPO / "CHANGELOG.md", "What's new in Odist", "What changed in every version of Odist.", "changes")]:
    raw = source.read_text(encoding="utf-8")
    first, rest = raw.split("\n", 1)
    if key == "changes": first = "# What's new"
    body, heads = markdown(rest)
    nav = "".join(f'<a href="#{slug(t)}"' + (' class="call"' if l == 3 else "") + f'>{inline(t.split("(")[0]).replace("<code>", "").replace("</code>", "")}</a>' for l, t in heads if l == 2 or t.startswith("odist."))
    for link in re.findall(r'href="#([^"]+)"', body):
        assert f'id="{link}"' in body, link
    page(name, title, text, f'<div class="reading"><nav class="chapters" aria-label="Chapters">{nav}</nav><main class="paper"><h1>{html.escape(first[2:])}</h1>{body}</main></div>', key)
print("built")
