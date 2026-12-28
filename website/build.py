import html, pathlib, re, shutil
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

def slug(text):
    return re.sub(r"[^a-z0-9]+", "-", re.sub(r"[`*]", "", text).lower()).strip("-")

def markdown(text):
    out, heads, lines, i = [], [], text.splitlines(), 0
    while i < len(lines):
        line = lines[i]
        if line.startswith("```"):
            i += 1; code = []
            while not lines[i].startswith("```"):
                code.append(lines[i]); i += 1
            out.append("<pre tabindex=\"0\"><code>" + html.escape("\n".join(code), quote=False) + "</code></pre>")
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
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<meta name="description" content="{html.escape(text)}">
<link rel="icon" href="img/icon.svg" type="image/svg+xml">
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
shots = [("light", "Odist light", "shot2.png", "A chapter about import and export in the light colours of Odist"), ("dark", "Odist dark", "shot1.png", "A chapter with a table and the table settings in the dark colours of Odist"), ("naysayer", "Naysayer", "shot3.png", "A chapter with two columns in the colour scheme Naysayer")]
pictures = "".join(f'<img data-shot="{k}" src="img/{f}" width="2559" height="1393" alt="{a}">' for k, t, f, a in shots)
buttons = "".join(f'<button type="button" id="scheme-{k}" data-scheme="{k}"><i></i>{t}</button>' for k, t, f, a in shots)
GALLERY = [("facing", "Facing pages", "Sapphire with metallic colours"), ("palette", "Command palette", "Rosé Pine"), ("search", "Search in all chapters", "Steel Blue"), ("changes", "Comments and tracked changes", "Everforest"), ("revisions", "Revisions", "Kanagawa"), ("split", "Two chapters side by side", "Nord"), ("hints", "Vim mode with key hints", "Gruvbox"), ("contents", "Table of contents of a project", "Solarized"), ("keys", "Key bindings", "Catppuccin"), ("export", "Export", "Odist"), ("preferences", "Preferences", "Oxocarbon"), ("free", "Distraction-free mode", "Vague")]
gallery = "".join(f'<a href="img/gallery/{k}.webp"><img src="img/gallery/{k}-small.webp" width="800" height="500" loading="lazy" alt=""><b>{t}</b><span>{c}</span></a>' for k, t, c in GALLERY)
page("index.html", "Odist", tagline, f'''<main class="front">
<section class="top"><div><h1>Structured document editor</h1><p class="lead">{tagline}</p></div>
<div class="get"><a class="button" id="get" href="#download">Download</a><p id="version">Windows, macOS and Linux</p></div></section>
<div class="schemes" role="group" aria-label="Colour scheme">{buttons}</div>
<div class="shots">{pictures}</div>
<section id="download"><h2>Download</h2>
<div class="wide"><table class="files"><thead><tr><th>System</th><th>Processor</th><th>File</th></tr></thead><tbody>{rows}</tbody></table></div>
<div class="notes"><div><h3>Starting it</h3><p>Odist is one file and needs no installation. On Linux, make it executable first: <code>chmod +x odist-linux-x86_64</code></p></div>
<div><h3>Warnings</h3><p>The files have no certificate from Microsoft or Apple yet, so Windows and macOS warn about them. These are test versions. Keep a backup of your work.</p></div>
<div><h3>Older versions</h3><p>All versions are on the <a href="{GITHUB}/releases">releases page</a>.</p></div></div></section>
<section id="gallery"><h2>Gallery</h2><div class="gallery">{gallery}</div></section>
<dialog id="large" aria-label="Large picture"><figure><img id="picture" alt=""><figcaption><span id="caption"></span><button type="button" id="before">Previous</button><button type="button" id="after">Next</button><button type="button" id="close">Close</button></figcaption></figure></dialog>
</main>''', "")

for name, source, title, text, key in [("extensions.html", HERE / "extensions.md", "Odist extension guide", "How to write an extension for Odist in Lua, with every function of the API.", "extensions"), ("changes.html", REPO / "CHANGELOG.md", "What's new in Odist", "What changed in every version of Odist.", "changes")]:
    raw = source.read_text(encoding="utf-8")
    first, rest = raw.split("\n", 1)
    if key == "changes": first = "# What's new"
    body, heads = markdown(rest)
    nav = "".join(f'<a href="#{slug(t)}">{inline(t).replace("<code>", "").replace("</code>", "")}</a>' for l, t in heads if l == 2)
    page(name, title, text, f'<div class="reading"><nav class="chapters" aria-label="Chapters">{nav}</nav><main class="paper"><h1>{html.escape(first[2:])}</h1>{body}</main></div>', key)
print("built")
