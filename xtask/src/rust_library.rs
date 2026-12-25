use crate::licences::{Kind, Part};
use crate::problem::{Problem, at};
use crate::tools::{Workspace, output};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

const NOTICES: &str = "share/doc/rust/COPYRIGHT-library.html";
const TEXTS: &str = "share/doc/rust/licenses";
const OWN_LICENCES: [&str; 3] = ["Apache-2.0.txt", "LLVM-exception.txt", "Unicode-3.0.txt"];
const TITLE: &str = "<h1>";
const TEXT_START: &str = "<pre>";
const TEXT_END: &str = "</pre>";

pub fn rust_library(workspace: &Workspace) -> Result<Part, Problem> {
    let mut asking = workspace.rustc();
    asking.args(["--print", "sysroot"]);
    let sysroot = output(asking)?;
    let sysroot = Path::new(sysroot.trim());
    let mut asking = workspace.rustc();
    asking.arg("--version");
    let version = output(asking)?;
    let version = version.split_whitespace().nth(1);
    let read = |path: &Path| fs::read_to_string(path).map_err(at(path));
    let mut texts = vec![as_text(&read(&sysroot.join(NOTICES))?)];
    for name in OWN_LICENCES {
        texts.push(read(&sysroot.join(TEXTS).join(name))?);
    }
    Ok(Part {
        name: "Rust standard library".to_owned(),
        version: version.ok_or(Problem::Output("rustc"))?.to_owned(),
        kind: Kind::Library,
        licence: "Apache-2.0, and those of its parts".to_owned(),
        texts,
    })
}

fn as_text(html: &str) -> String {
    let mut rest = html.find(TITLE).and_then(|start| html.get(start..));
    let mut out = String::new();
    let mut texts: Vec<&str> = Vec::new();
    while let Some((before, after)) = rest.and_then(|rest| rest.split_once(TEXT_START)) {
        add_lines(&mut out, before);
        let (text, after) = after.split_once(TEXT_END).unwrap_or((after, ""));
        let text = text.trim();
        let known = texts.iter().position(|known| *known == text);
        let number = known.unwrap_or(texts.len());
        if known.is_none() {
            texts.push(text);
        }
        let _ = writeln!(out, "[notice {}]", number + 1);
        rest = Some(after);
    }
    add_lines(&mut out, rest.unwrap_or(html));
    for (text, number) in texts.iter().zip(1..) {
        let _ = write!(out, "\n[notice {number}]\n\n{}\n", readable(text));
    }
    out
}

fn add_lines(out: &mut String, html: &str) {
    let mut text = String::new();
    let mut is_inside = false;
    for letter in html.chars() {
        match letter {
            '<' => is_inside = true,
            '>' if is_inside => is_inside = false,
            _ if !is_inside => text.push(letter),
            _ => {}
        }
    }
    let text = readable(&text);
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    for line in lines {
        out.push_str(line);
        out.push('\n');
    }
}

fn readable(text: &str) -> String {
    let named = [
        ("&#60;", "<"),
        ("&lt;", "<"),
        ("&#62;", ">"),
        ("&gt;", ">"),
        ("&#34;", "\""),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&#38;", "&"),
        ("&amp;", "&"),
    ];
    let mut text = text.to_owned();
    for (written, letter) in named {
        text = text.replace(written, letter);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_become_text_and_repeated_ones_are_kept_once() {
        let html = "<title>x</title><h1>Notices</h1>\n\n<p><b>By:</b> A &#60;a@b.c&#62;</p>\
                    <pre>\n one\n  two &#39;x&#39;\n</pre><p>B</p><pre>other</pre>\
                    <p>C</p><pre>\n one\n  two &#39;x&#39;\n</pre><p>end</p>";
        let expected = "Notices\nBy: A <a@b.c>\n[notice 1]\nB\n[notice 2]\nC\n[notice 1]\nend\n\
                        \n[notice 1]\n\none\n  two 'x'\n\n[notice 2]\n\nother\n";
        assert_eq!(as_text(html), expected);
    }

    #[test]
    fn the_notices_of_this_toolchain_are_found() {
        let Ok(workspace) = Workspace::find() else {
            return;
        };
        let part = rust_library(&workspace).unwrap();
        assert!(part.texts[0].contains("hashbrown"));
        assert!(part.texts[0].contains("Unicode"));
        assert!(!part.texts[0].contains("&#"));
        assert!(part.texts[1].contains("Apache License"));
    }
}
