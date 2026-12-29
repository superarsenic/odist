#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Group {
    pub sequence: &'static str,
    pub label: &'static str,
}

const fn group(sequence: &'static str, label: &'static str) -> Group {
    Group { sequence, label }
}

pub const LEADER_GROUPS: &[Group] = &[
    group("a", "align and columns"),
    group("b", "box"),
    group("c", "chapter"),
    group("d", "dictionary and spelling"),
    group("e", "edit"),
    group("f", "format"),
    group("g", "go to"),
    group("i", "insert"),
    group("l", "list"),
    group("m", "margin: comments, changes"),
    group("o", "outline"),
    group("s", "style"),
    group("S", "Split window"),
    group("t", "table"),
    group("v", "view"),
    group("vA", "Accent colour"),
    group("vB", "Background of window"),
    group("vC", "Colour scheme"),
    group("vI", "Interface size"),
    group("vS", "Style of interface"),
    group("vT", "Text cursor"),
    group("fc", "colour of text"),
    group("fh", "highlight"),
    group("ft", "text style"),
    group("ti", "insert rows and columns"),
    group("td", "delete"),
    group("tm", "move row or column"),
    group("ts", "select"),
    group("tc", "cells"),
    group("tw", "width and height"),
    group("ta", "align table"),
    group("tl", "lines and header"),
    group("to", "order and convert"),
    group("tf", "fill of cells"),
    group("tr", "ready-made looks"),
    group("trh", "header"),
    group("trs", "stripes"),
    group("trl", "lines"),
    group("trg", "grid"),
];
