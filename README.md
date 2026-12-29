# Web page of Odist

This branch holds the [web page of Odist](https://superarsenic.github.io/odist/). It is built with [Zola](https://www.getzola.org) 0.23.6. A push to this branch publishes it.

| What | Where |
|---|---|
| Text, downloads and gallery of the start page | `content/_index.md` |
| Layout | `templates` |
| Colours, scripts, fonts and pictures | `static` |
| List of the pages in the documentation | `docs.toml` |

These parts come from the branch `main`, and a push there publishes them too:

- the documentation, from the folder `docs`
- "What's new", from `CHANGELOG.md`
- the code signing policy, from `CODE_SIGNING_POLICY.md`
- the colour schemes

To see the page on your computer, install Zola and Python, and put a copy of the branch `main` beside this folder with the name `scribe-rust`. The variable `ODIST` can name another folder. Then run:

```
python build.py serve
```

To add a page to the documentation, add a Markdown file to `docs` in the branch `main`, and its name to `docs.toml`.
