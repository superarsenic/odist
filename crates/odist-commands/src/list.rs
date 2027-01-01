use crate::command::{Category, Command, Condition};

macro_rules! commands {
    ($($category:ident {
        $($id:literal, $title:literal, $needs:ident, [$($shortcut:literal),*], $leader:literal;)*
    })*) => {
        &[$($(Command {
            id: $id,
            title: $title,
            category: Category::$category,
            needs: Condition::$needs,
            shortcuts: &[$($shortcut),*],
            leader: $leader,
        },)*)*]
    };
}

pub const COMMANDS: &[Command] = commands! {
    Application {
        "app.quit", "Quit", Always, ["Mod+Q"], "Q";
        "app.preferences", "Preferences…", Always, ["Mod+Alt+,"], ",";
        "app.preferences.export", "Export preferences…", Always, [], "E";
        "app.preferences.import", "Import preferences…", Always, [], "I";
        "app.extensions", "Extensions…", Always, [], "X";
        "app.extensions.vim", "Vim Mode extension", Always, [], "vV";
        "app.extensions.review", "Review extension", Always, [], "mR";
        "app.extensions.revisions", "Revisions extension", Always, [], "vK";
        "app.extensions.ttrpg", "TTRPG extension", Always, [], "vG";
        "app.extensions.tags", "Tags extension", Always, [], "vH";
        "app.keyBindings", "Key bindings…", Always, ["F1"], "K";
        "app.keyBindings.file", "Key bindings file", Always, [], "vY";
        "app.vimMappings", "Vim mappings file", HasVim, [], "vM";
        "app.welcome", "Welcome screen", Always, [], "W";
        "app.about", "About Odist", Always, [], "?";
        "app.checkForUpdates", "Update Odist", Always, [], "U";
        "app.website", "Website of Odist", Always, [], "H";
    }
    Document {
        "document.checkpoint", "Save checkpoint", HasChapter, ["Mod+S", "Save"], "w";
    }
    Edit {
        "editor.undo", "Undo", CanUndo, ["Mod+Z", "Alt+Backspace", "Undo"], "u";
        "editor.redo", "Redo", CanRedo, ["Mod+Y", "Alt+Shift+Backspace", "Mod+Shift+Z", "Redo"], "r";
        "editor.revision.create", "New revision", HasRevisions, ["Mod+Alt+R"], "er";
        "editor.revision.show", "Revisions…", HasRevisions, ["Mod+Alt+Shift+R"], "eR";
        "editor.spelling.suggest", "Spelling suggestions…", HasChapter, ["F7"], "ds";
        "editor.spelling.addToProject", "Add to project dictionary", OnUnknownWord, [], "dp";
        "editor.spelling.addToPersonal", "Add to your dictionary", OnUnknownWord, [], "dy";
        "editor.spelling.list", "Unknown words…", Always, [], "dl";
        "editor.language.chapter", "Chapter language…", HasChapter, [], "dC";
        "editor.language.text", "Text language…", HasChapter, [], "dt";
        "editor.spelling.words", "Added words…", Always, [], "dw";
        "editor.comment.add", "Add comment", HasChapter, ["Mod+Alt+N"], "ma";
        "editor.comment.answer", "Answer comment", OnComment, ["Mod+Alt+Enter"], "mr";
        "editor.comment.change", "Change comment", OnComment, [], "mc";
        "editor.comment.resolve", "Resolve comment", OnComment, [], "mx";
        "editor.comment.revise", "New revision from comment", OnComment, [], "mv";
        "editor.comment.delete", "Delete comment", OnComment, [], "md";
        "editor.comment.next", "Next comment", HasComments, ["Mod+Alt+PgDown"], "mn";
        "editor.comment.previous", "Previous comment", HasComments, ["Mod+Alt+PgUp"], "mp";
        "editor.revision.list", "Revision list", HasRevisions, [], "ev";
        "editor.extensionBlock.list", "TTRPG blocks", HasTtrpg, [], "eg";
        "editor.tag.list", "Tag list", HasTags, [], "eh";
        "editor.version.save", "Save version…", HasRevisions, [], "eV";
        "editor.version.switch", "Switch version…", HasRevisions, [], "es";
        "editor.change.track", "Track changes", HasChapter, ["Mod+Alt+Shift+E"], "mt";
        "editor.change.show", "Show changes as accepted", HasChanges, [], "mh";
        "editor.change.accept", "Accept change", OnChange, [], "my";
        "editor.change.reject", "Reject change", OnChange, [], "mu";
        "editor.change.acceptAll", "Accept all changes", HasChanges, [], "mY";
        "editor.change.rejectAll", "Reject all changes", HasChanges, [], "mU";
        "editor.change.next", "Next change", HasChanges, [], "mN";
        "editor.change.previous", "Previous change", HasChanges, [], "mP";
        "editor.comment.list", "Comment list", HasReview, [], "ml";
        "editor.selectAll", "Select all", HasChapter, ["Mod+A"], "ea";
        "editor.copy", "Copy", HasSelection, ["Mod+C", "Mod+Ins", "Copy"], "ec";
        "editor.cut", "Cut", HasSelection, ["Mod+X", "Shift+Del", "Cut"], "ex";
        "editor.paste", "Paste", HasChapter, ["Mod+V", "Shift+Ins", "Paste"], "ep";
        "editor.pasteOriginal", "Paste with original look", HasChapter, ["Mod+Alt+V"], "eo";
        "editor.pastePlain", "Paste as plain text", HasChapter, ["Mod+Shift+V"], "eP";
        "editor.pasteKeepsLook.toggle", "Always keep original look", Always, [], "ek";
        "editor.markdownShortcuts.toggle", "Markdown shortcuts", Always, [], "em";
        "editor.lineBreak", "Line break", CanType, ["Shift+Enter"], "el";
        "editor.find", "Find…", HasChapter, ["Mod+F"], "/";
        "editor.replace", "Find and replace…", HasChapter, ["Mod+H"], "R";
        "editor.findInProject", "Find in all chapters…", HasChapters, ["Mod+Shift+F"], "c/";
        "editor.findNext", "Next match", HasSearchPattern, ["F3"], "en";
        "editor.findPrevious", "Previous match", HasSearchPattern, ["Shift+F3"], "eN";
    }
    Navigation {
        "palette.navigate", "Go to chapter…", Always, ["Mod+P"], " ";
        "palette.commands", "Command palette…", Always, ["Mod+Shift+P"], ":";
        "palette.headings", "Go to heading…", Always, ["Mod+Shift+O"], "h";
        "editor.link.open", "Open link", OnLink, ["Alt+Enter"], "ko";
        "editor.place.back", "Back", HasChapter, ["Alt+Left"], "gb";
        "editor.place.forward", "Forward", HasChapter, ["Alt+Right"], "gf";
        "editor.column.next", "Next column", HasChapter, [], "gl";
        "editor.column.previous", "Previous column", HasChapter, [], "gh";
        "view.outline.focus", "Go to outline", Always, ["Mod+Alt+O"], "oo";
        "view.minimap.focus", "Go to minimap", Always, [], "om";
        "view.links.focus", "Go to links to this chapter", Always, [], "ol";
    }
    Window {
        "window.minimize", "Minimize window", Always, [], "vn";
        "window.toggleMaximized", "Maximize window", Always, [], "vx";
    }
    View {
        "view.outline.toggle", "Outline", Always, [], "os";
        "view.minimap.toggle", "Minimap", Always, [], "oM";
        "view.links.toggle", "Links to this chapter", Always, [], "oL";
        "view.sidebar.toggle", "Chapters sidebar", Always, ["F9"], "cs";
        "view.pageSetup.toggle", "Settings panel", Always, ["Shift+F9"], "vs";
        "view.pageSetup.reset", "Reset page setup", HasChangedPageSetup, [], "vR";
        "view.sidebar.wider", "Wider chapters sidebar", HasSidebar, [], "v>";
        "view.sidebar.narrower", "Narrower chapters sidebar", HasSidebar, [], "v<";
        "view.pageSetup.wider", "Wider settings panel", HasSettingsPanel, [], "v}";
        "view.pageSetup.narrower", "Narrower settings panel", HasSettingsPanel, [], "v{";
        "view.panels.resetWidths", "Reset panel widths", HasOwnPanelWidths, [], "vW";
        "view.menuBar.toggle", "Menu bar", ShowsBars, [], "vm";
        "view.toolbar.toggle", "Toolbar", ShowsBars, [], "vk";
        "view.statusBar.toggle", "Status bar", ShowsBars, [], "vb";
        "view.distractionFree.toggle", "Distraction-free mode", Always, ["F11"], "vz";
        "view.theme.toggle", "Dark mode", Always, [], "vd";
        "view.theme.system", "System theme", Always, [], "vD";
        "view.palette.odist", "Colour scheme: Odist", Always, [], "vCs";
        "view.palette.steelblue", "Colour scheme: Steel Blue", Always, [], "vCb";
        "view.palette.sapphire", "Colour scheme: Sapphire", Always, [], "vCp";
        "view.palette.nord", "Colour scheme: Nord", Always, [], "vCn";
        "view.palette.solarized", "Colour scheme: Solarized", Always, [], "vCo";
        "view.palette.gruvbox", "Colour scheme: Gruvbox", Always, [], "vCg";
        "view.palette.rosepine", "Colour scheme: Rosé Pine", Always, [], "vCr";
        "view.palette.oxocarbon", "Colour scheme: Oxocarbon", Always, [], "vCx";
        "view.palette.naysayer", "Colour scheme: Naysayer", Always, [], "vCy";
        "view.palette.vague", "Colour scheme: Vague", Always, [], "vCv";
        "view.palette.catppuccin", "Colour scheme: Catppuccin", Always, [], "vCc";
        "view.palette.everforest", "Colour scheme: Everforest", Always, [], "vCe";
        "view.palette.kanagawa", "Colour scheme: Kanagawa", Always, [], "vCk";
        "view.palette.contrast", "Colour scheme: High contrast", Always, [], "vCh";
        "view.palette.warmcontrast", "Colour scheme: Warm contrast", Always, [], "vCw";
        "view.metallicColors.toggle", "Metallic colours", Always, [], "vCm";
        "view.accent.scheme", "Accent: Like the scheme", Always, [], "vAs";
        "view.accent.blue", "Accent: Blue", Always, [], "vAb";
        "view.accent.teal", "Accent: Teal", Always, [], "vAt";
        "view.accent.green", "Accent: Green", Always, [], "vAg";
        "view.accent.yellow", "Accent: Yellow", Always, [], "vAy";
        "view.accent.orange", "Accent: Orange", Always, [], "vAo";
        "view.accent.red", "Accent: Red", Always, [], "vAr";
        "view.accent.pink", "Accent: Pink", Always, [], "vAp";
        "view.accent.purple", "Accent: Purple", Always, [], "vAu";
        "view.accent.own", "Accent: Your own…", Always, [], "vAc";
        "view.cursor.line", "Cursor: Line", Always, [], "vTl";
        "view.cursor.block", "Cursor: Block", Always, [], "vTb";
        "view.cursor.underline", "Cursor: Underline", Always, [], "vTu";
        "view.cursor.thin", "Cursor thickness: Thin", Always, [], "vTt";
        "view.cursor.normal", "Cursor thickness: Normal", Always, [], "vTn";
        "view.cursor.thick", "Cursor thickness: Thick", Always, [], "vTk";
        "view.cursor.accent", "Cursor colour: Accent", Always, [], "vTa";
        "view.cursor.text", "Cursor colour: Text", Always, [], "vTx";
        "view.cursor.own", "Cursor colour: Your own…", Always, [], "vTc";
        "view.cursorBlinks.toggle", "Blinking cursor", Always, [], "vTi";
        "view.interfaceFont", "Interface font…", Always, [], "vIf";
        "view.interfaceSize.small", "Interface size: Small", Always, [], "vIs";
        "view.interfaceSize.normal", "Interface size: Normal", Always, [], "vIn";
        "view.interfaceSize.large", "Interface size: Large", Always, [], "vIl";
        "view.interfaceSize.veryLarge", "Interface size: Very large", Always, [], "vIv";
        "view.interfaceSize.largest", "Interface size: Largest", Always, [], "vIx";
        "view.compact.toggle", "Compact interface", Always, [], "vIc";
        "view.interfaceStyle.standard", "Interface style: Standard", Always, [], "vSs";
        "view.interfaceStyle.blocky", "Interface style: Blocky", Always, [], "vSb";
        "view.interfaceStyle.round", "Interface style: Round", Always, [], "vSr";
        "view.strongBorders.toggle", "Strong borders", Always, [], "vSo";
        "view.background.solid", "Background: Solid", Always, [], "vBs";
        "view.background.tinted", "Background: Tinted", Always, [], "vBt";
        "view.background.translucent", "Background: Translucent", Always, [], "vBl";
        "view.transparency.low", "Transparency: Low", Always, [], "vBo";
        "view.transparency.medium", "Transparency: Medium", Always, [], "vBm";
        "view.transparency.high", "Transparency: High", Always, [], "vBh";
        "view.transparency.highest", "Transparency: Highest", Always, [], "vBx";
        "view.whitePages.toggle", "Dark pages", HasDarkPages, [], "vw";
        "view.pageless.toggle", "Pageless", HasChapter, ["Mod+Alt+L"], "vp";
        "view.footnotesOnPages.toggle", "Footnotes on pages", HasPages, [], "vF";
        "view.facingPages.toggle", "Facing pages", HasPages, [], "v2";
        "view.firstPageAlone.toggle", "First page on the right", HasPages, [], "v1";
        "view.centerPages", "Centre pages", HasChapter, [], "vc";
        "view.zoomIn", "Zoom in", CanZoomIn, ["Mod+=", "Mod++", "Mod+Shift++"], "v+";
        "view.zoomOut", "Zoom out", CanZoomOut, ["Mod+-", "Mod+_"], "v-";
        "view.zoomReset", "Actual size", Always, ["Mod+0"], "v0";
        "view.zoomFitWidth", "Fit page width", HasPages, [], "v=";
        "view.lineNumbers.toggle", "Line numbers", Always, [], "vl";
        "view.relativeLineNumbers.toggle", "Relative line numbers", HasVim, [], "vr";
        "view.paragraphBars.toggle", "Paragraph bars", Always, [], "v|";
        "view.whichKey.toggle", "Key hints", HasVim, [], "vh";
        "view.vimDisplayLines.toggle", "Move by screen lines", HasVim, [], "vj";
        "view.spelling.toggle", "Check spelling", Always, [], "dc";
        "view.comments.toggle", "Comments", HasReview, [], "ms";
        "view.resolvedComments.toggle", "Resolved comments", HasReview, [], "mS";
        "view.tableGuides.toggle", "Table guides", Always, [], "vg";
        "view.tableSettings.automatic", "Automatic table settings", Always, [], "vt";
        "view.panelFollowsCursor.toggle", "Settings follow cursor", Always, [], "vf";
        "view.split.right", "Split right", HasRoomForSplit, ["Mod+Alt+Right"], "Sv";
        "view.split.down", "Split down", HasRoomForSplit, ["Mod+Alt+Down"], "Ss";
        "view.split.next", "Next split", HasSplits, ["F6"], "Sw";
        "view.split.previous", "Previous split", HasSplits, ["Shift+F6"], "Sp";
        "view.split.focusLeft", "Go to left split", HasSplitLeft, [], "Sh";
        "view.split.focusRight", "Go to right split", HasSplitRight, [], "Sl";
        "view.split.focusUp", "Go to upper split", HasSplitAbove, [], "Sk";
        "view.split.focusDown", "Go to lower split", HasSplitBelow, [], "Sj";
        "view.split.wider", "Wider split", HasSplitsSideBySide, [], "S>";
        "view.split.narrower", "Narrower split", HasSplitsSideBySide, [], "S<";
        "view.split.taller", "Taller split", HasSplitsAboveEachOther, [], "S+";
        "view.split.shorter", "Shorter split", HasSplitsAboveEachOther, [], "S-";
        "view.split.equalize", "Equal splits", HasSplits, [], "S=";
        "view.split.close", "Close split", HasSplits, ["Mod+Shift+W"], "Sc";
        "view.split.only", "Close other splits", HasSplits, [], "So";
    }
    Editor {
        "editor.vim.toggle", "Vim mode", Always, ["Mod+Alt+Shift+V"], "vv";
    }
    Style {
        "editor.style.apply.body", "Body text", HasStyle, ["Alt+0"], "sb";
        "editor.style.apply.title", "Title", HasStyle, ["Alt+T"], "st";
        "editor.style.apply.subtitle", "Subtitle", HasStyle, ["Alt+Shift+T"], "ss";
        "editor.style.apply.caption", "Caption", HasStyle, [], "sc";
        "editor.style.apply.footnote", "Footnote text", HasStyle, [], "sf";
        "editor.style.apply.quote", "Quote", HasStyle, ["Alt+Q"], "sq";
        "editor.style.apply.heading1", "Heading 1", HasStyle, ["Alt+1"], "s1";
        "editor.style.apply.heading2", "Heading 2", HasStyle, ["Alt+2"], "s2";
        "editor.style.apply.heading3", "Heading 3", HasStyle, ["Alt+3"], "s3";
        "editor.style.apply.heading4", "Heading 4", HasStyle, ["Alt+4"], "s4";
        "editor.style.apply.heading5", "Heading 5", HasStyle, ["Alt+5"], "s5";
        "editor.style.apply.heading6", "Heading 6", HasStyle, ["Alt+6"], "s6";
        "editor.styles.edit", "Edit styles…", Always, ["Mod+Alt+S"], "se";
        "editor.style.update", "Update style", HasChapter, ["Mod+Alt+U"], "su";
        "editor.style.reset", "Reset style", HasChangedStyle, [], "sr";
    }
    Format {
        "editor.format.bold", "Bold", HasChapter, ["Mod+B"], "fb";
        "editor.format.italic", "Italic", HasChapter, ["Mod+I"], "fi";
        "editor.format.underline", "Underline", HasChapter, ["Mod+U"], "fu";
        "editor.format.allCaps", "All caps", HasChapter, ["Mod+Shift+A"], "fa";
        "editor.format.smallCaps", "Small caps", HasChapter, ["Mod+Shift+K"], "fS";
        "editor.format.strikethrough", "Strikethrough", HasChapter, ["Mod+Shift+X"], "fs";
        "editor.format.superscript", "Superscript", HasChapter, ["Mod+."], "f^";
        "editor.format.subscript", "Subscript", HasChapter, ["Mod+,"], "f_";
        "editor.format.larger", "Larger text", HasChapter, ["Mod+Shift+.", "Mod+Shift+>"], "f+";
        "editor.format.smaller", "Smaller text", HasChapter, ["Mod+Shift+,", "Mod+Shift+<"], "f-";
        "editor.format.clear", "Clear formatting", HasChapter, ["Mod+\\"], "f0";
        "editor.format.color.grey", "Grey text", HasChapter, [], "fce";
        "editor.format.color.red", "Red text", HasChapter, [], "fcr";
        "editor.format.color.orange", "Orange text", HasChapter, [], "fco";
        "editor.format.color.yellow", "Yellow text", HasChapter, [], "fcy";
        "editor.format.color.green", "Green text", HasChapter, [], "fcg";
        "editor.format.color.blue", "Blue text", HasChapter, [], "fcb";
        "editor.format.color.purple", "Purple text", HasChapter, [], "fcp";
        "editor.format.color.none", "Automatic text colour", HasChapter, [], "fcn";
        "editor.format.highlight.grey", "Grey highlight", HasChapter, [], "fhe";
        "editor.format.highlight.red", "Red highlight", HasChapter, [], "fhr";
        "editor.format.highlight.orange", "Orange highlight", HasChapter, [], "fho";
        "editor.format.highlight.yellow", "Yellow highlight", HasChapter, ["Mod+Shift+H"], "fhy";
        "editor.format.highlight.green", "Green highlight", HasChapter, [], "fhg";
        "editor.format.highlight.blue", "Blue highlight", HasChapter, [], "fhb";
        "editor.format.highlight.purple", "Purple highlight", HasChapter, [], "fhp";
        "editor.format.highlight.none", "No highlight", HasChapter, [], "fhn";
        "editor.format.font", "Font…", HasChapter, [], "ff";
        "editor.format.size", "Text size…", HasChapter, [], "fz";
        "editor.link.remove", "Remove link", OnLink, [], "kr";
    }
    Paragraph {
        "editor.align.start", "Align left", HasChapter, ["Mod+Shift+L"], "al";
        "editor.align.center", "Centre", HasChapter, ["Mod+Shift+E"], "ac";
        "editor.align.end", "Align right", HasChapter, ["Mod+Shift+R"], "ar";
        "editor.align.justify", "Justify", HasChapter, ["Mod+Shift+J"], "aj";
        "editor.paragraph.indent", "Indent more", HasChapter, ["Mod+M"], "ai";
        "editor.paragraph.outdent", "Indent less", HasChapter, ["Mod+Shift+M"], "ao";
        "editor.paragraph.keepWithNext", "Keep with next paragraph", HasChapter, [], "ak";
        "editor.paragraph.clear", "Reset paragraph spacing", HasChapter, [], "ax";
        "editor.columns.0", "Automatic columns", HasChapter, [], "a0";
        "editor.columns.1", "One column", HasChapter, [], "a1";
        "editor.columns.2", "Two columns", HasChapter, [], "a2";
        "editor.columns.3", "Three columns", HasChapter, [], "a3";
    }
    Box {
        "editor.callout.choose", "Box…", CanHoldBox, ["Mod+Alt+B"], "bo";
        "editor.callout.note", "Note", HasBoxStyle, [], "bn";
        "editor.callout.tip", "Tip", HasBoxStyle, [], "bt";
        "editor.callout.warning", "Warning", HasBoxStyle, [], "bw";
        "editor.callout.sidebar", "Sidebar", HasBoxStyle, [], "bs";
        "editor.callout.read-aloud", "Read-aloud text", HasBoxStyle, [], "br";
        "editor.callout.color", "Box colour…", InBox, [], "bc";
        "editor.callout.label", "Box label…", InBox, [], "bl";
        "editor.callout.remove", "Remove box", InBox, [], "bu";
        "editor.callout.paragraphBefore", "Paragraph above box", InBox, [], "ba";
        "editor.callout.paragraphAfter", "Paragraph below box", InBox, [], "bb";
        "editor.callout.properties", "Box settings", InBox, [], "bp";
        "editor.callout.styles", "Edit box styles…", Always, [], "be";
    }
    Footnote {
        "editor.footnote.insert", "Footnote", CanHoldFootnote, ["Mod+Alt+F"], "if";
        "editor.footnote.follow", "Go to footnote", CanFollowFootnote, [], "ig";
    }
    Image {
        "editor.image.insert", "Image…", HasChapter, [], "ii";
        "editor.image.insertInText", "Image in text…", HasChapter, [], "it";
        "editor.image.caption", "Image caption", OnBlockImage, [], "iC";
        "editor.image.describe", "Image description…", OnImage, [], "id";
        "editor.image.wider", "Wider image", OnImage, [], "iw";
        "editor.image.narrower", "Narrower image", OnImage, [], "in";
        "editor.image.half", "Image at half width", OnBlockImage, [], "iH";
        "editor.image.full", "Image at full width", OnBlockImage, [], "iF";
        "editor.image.original", "Original image size", OnBlockImage, [], "io";
        "editor.image.textHigh", "Image as high as text", OnInlineImage, [], "ih";
        "editor.image.centered", "Centre image on text", OnInlineImage, [], "iv";
        "editor.image.properties", "Image settings", OnImage, [], "iP";
        "editor.image.move", "Move image in or out of text", OnImage, [], "im";
    }
    Insert {
        "editor.link.edit", "Link…", CanHoldLink, ["Mod+K"], "kk";
        "editor.horizontalLine.insert", "Horizontal line", HasChapter, [], "i-";
        "editor.contents.insert", "Table of contents", HasChapter, [], "iT";
        "editor.contents.project", "List the whole project", OnContents, [], "iL";
        "editor.contents.chapterTitles", "List chapter titles", OnContentsOfProject, [], "iA";
        "editor.contents.pageNumbers", "Page numbers in contents", OnContents, [], "iN";
        "editor.contents.moreLevels", "List one more level", OnContents, [], "i>";
        "editor.contents.fewerLevels", "List one level fewer", OnContents, [], "i<";
        "editor.contents.properties", "Contents settings", OnContents, [], "iE";
        "editor.contents.open", "Go to listed heading…", OnContents, ["Alt+Enter"], "iO";
        "editor.extensionBlock.insert", "Block…", HasExtensionBlocks, [], "ix";
        "editor.extensionBlock.remove", "Remove block", InExtensionBlock, [], "iX";
        "editor.extensionBlock.styles", "Edit block styles…", Always, [], "iS";
        "editor.break.page", "Page break", CanHoldBreak, ["Mod+Enter"], "ip";
        "editor.break.section", "Section break, new page", CanHoldBreak, [], "is";
        "editor.break.continuous", "Continuous section break", CanHoldBreak, [], "ic";
        "editor.break.remove", "Remove break", HasBreak, [], "ir";
    }
    List {
        "editor.list.number", "Numbered list", HasChapter, ["Mod+Shift+7"], "ln";
        "editor.list.bullet", "Bulleted list", HasChapter, ["Mod+Shift+8"], "lb";
        "editor.list.task", "Task list", HasChapter, ["Mod+Shift+9"], "lt";
        "editor.list.continuation", "Paragraph without marker", HasChapter, [], "lp";
        "editor.list.check", "Tick task", OnTask, ["Alt+Enter"], "lx";
        "editor.list.indent", "Indent list item", CanIndentListItem, [], "li";
        "editor.list.outdent", "Outdent list item", CanOutdentListItem, [], "lo";
        "editor.list.restart", "Restart numbering", OnNumberedItem, [], "lr";
        "editor.list.continue", "Continue numbering", OnNumberedItem, [], "lc";
    }
    Table {
        "editor.table.insert", "Insert table", CanHoldTable, ["Mod+Alt+T"], "tn";
        "editor.table.insertSized", "Insert table…", CanHoldTable, [], "tN";
        "editor.table.pasteNested", "Paste as nested table", CanNestTable, [], "tip";
        "editor.table.fromText", "Paragraphs to table", CanBecomeTable, [], "tof";
        "editor.table.rowAbove", "Insert row above", InTable, [], "tia";
        "editor.table.rowBelow", "Insert row below", InTable, [], "tib";
        "editor.table.columnBefore", "Insert column left", InTable, [], "til";
        "editor.table.columnAfter", "Insert column right", InTable, [], "tir";
        "editor.table.duplicateRow", "Duplicate row", InTable, [], "tid";
        "editor.table.duplicateColumn", "Duplicate column", InTable, [], "tiD";
        "editor.table.moveRowUp", "Move row up", InTable, ["Alt+Shift+Up"], "tmu";
        "editor.table.moveRowDown", "Move row down", InTable, ["Alt+Shift+Down"], "tmd";
        "editor.table.moveColumnLeft", "Move column left", InTable, ["Alt+Shift+Left"], "tml";
        "editor.table.moveColumnRight", "Move column right", InTable, ["Alt+Shift+Right"], "tmr";
        "editor.table.deleteRow", "Delete row", InTable, [], "tdr";
        "editor.table.deleteColumn", "Delete column", InTable, [], "tdc";
        "editor.table.delete", "Delete table", InTable, [], "tdt";
        "editor.table.toText", "Table to paragraphs", InTable, [], "tot";
        "editor.table.selectCell", "Select cell", InTable, [], "tss";
        "editor.table.selectRow", "Select row", InTable, [], "tsr";
        "editor.table.selectColumn", "Select column", InTable, [], "tsc";
        "editor.table.selectTable", "Select table", InTable, [], "tst";
        "editor.table.headerRow", "Repeat header row", InTable, [], "tlh";
        "editor.table.distributeColumns", "Equal column widths", InTable, [], "tw=";
        "editor.table.distributeRows", "Equal row heights", InTable, [], "tw-";
        "editor.table.resetSizes", "Reset table sizes", InTable, [], "twr";
        "editor.table.fitContent", "Fit table to content", InTable, [], "twc";
        "editor.table.fitPage", "Fit table to page", InTable, [], "twp";
        "editor.table.placeLeft", "Align table left", InTable, [], "tal";
        "editor.table.placeCenter", "Centre table", InTable, [], "tac";
        "editor.table.placeRight", "Align table right", InTable, [], "tar";
        "editor.table.rowBreaks", "Break rows across pages", InTable, [], "twb";
        "editor.table.divide", "Split cell…", InTable, [], "tcd";
        "editor.table.formula", "Formula…", InTable, [], "tcf";
        "editor.table.properties", "Table settings", InTable, [], "tp";
        "editor.table.look", "Borders and shading…", InTable, [], "tb";
        "editor.table.styles", "Table styles…", InTable, [], "tt";
        "editor.table.totalRow", "Total row", InTable, [], "tlt";
        "editor.table.stripedRows", "Striped rows", InTable, [], "tls";
        "editor.table.stripedColumns", "Striped columns", InTable, [], "tlc";
        "editor.table.firstColumn", "Emphasized first column", InTable, [], "tlf";
        "editor.table.lastColumn", "Emphasized last column", InTable, [], "tll";
        "editor.table.merge", "Merge cells", CanMergeCells, [], "tcm";
        "editor.table.split", "Split merged cell", CanSplitCell, [], "tcs";
        "editor.table.sortAscending", "Sort rows A to Z", CanSortRows, [], "toa";
        "editor.table.sortDescending", "Sort rows Z to A", CanSortRows, [], "tod";
        "editor.table.sum", "Sum", CanHoldFormula, [], "tc+";
        "editor.table.caption", "Table caption", HasTable, [], "tC";
        "editor.table.splitTable", "Split table", CanSplitTable, [], "tos";
        "editor.table.joinTables", "Join tables", CanJoinTables, [], "toj";
        "editor.table.alignTop", "Align cell text top", InTable, [], "tct";
        "editor.table.alignMiddle", "Align cell text middle", InTable, [], "tcc";
        "editor.table.alignBottom", "Align cell text bottom", InTable, [], "tcb";
        "editor.table.textAcross", "Horizontal cell text", InTable, [], "tca";
        "editor.table.textUp", "Upward cell text", InTable, [], "tcu";
        "editor.table.textDown", "Downward cell text", InTable, [], "tcn";
        "editor.table.borders.all", "All borders", InTable, [], "tla";
        "editor.table.borders.outer", "Outer borders", InTable, [], "tlo";
        "editor.table.borders.horizontal", "Horizontal borders", InTable, [], "tlr";
        "editor.table.borders.none", "No borders", InTable, [], "tln";
        "editor.table.shade.none", "No shading", InTable, [], "tfn";
        "editor.table.shade.grey", "Grey shading", InTable, [], "tfe";
        "editor.table.shade.red", "Red shading", InTable, [], "tfr";
        "editor.table.shade.orange", "Orange shading", InTable, [], "tfo";
        "editor.table.shade.yellow", "Yellow shading", InTable, [], "tfy";
        "editor.table.shade.green", "Green shading", InTable, [], "tfg";
        "editor.table.shade.blue", "Blue shading", InTable, [], "tfb";
        "editor.table.shade.purple", "Purple shading", InTable, [], "tfp";
        "editor.table.style.simple", "Table style: Simple grid", InTable, [], "tr0";
        "editor.table.style.plain", "Table style: Plain", InTable, [], "trp";
        "editor.table.style.book", "Table style: Book", InTable, [], "trb";
        "editor.table.style.grey-header", "Table style: Grey header", InTable, [], "trhe";
        "editor.table.style.grey-stripes", "Table style: Grey stripes", InTable, [], "trse";
        "editor.table.style.grey-lines", "Table style: Grey lines", InTable, [], "trle";
        "editor.table.style.grey-grid", "Table style: Grey grid", InTable, [], "trge";
        "editor.table.style.blue-header", "Table style: Blue header", InTable, [], "trhb";
        "editor.table.style.blue-stripes", "Table style: Blue stripes", InTable, [], "trsb";
        "editor.table.style.blue-lines", "Table style: Blue lines", InTable, [], "trlb";
        "editor.table.style.blue-grid", "Table style: Blue grid", InTable, [], "trgb";
        "editor.table.style.green-header", "Table style: Green header", InTable, [], "trhg";
        "editor.table.style.green-stripes", "Table style: Green stripes", InTable, [], "trsg";
        "editor.table.style.green-lines", "Table style: Green lines", InTable, [], "trlg";
        "editor.table.style.green-grid", "Table style: Green grid", InTable, [], "trgg";
        "editor.table.style.orange-header", "Table style: Orange header", InTable, [], "trho";
        "editor.table.style.orange-stripes", "Table style: Orange stripes", InTable, [], "trso";
        "editor.table.style.orange-lines", "Table style: Orange lines", InTable, [], "trlo";
        "editor.table.style.orange-grid", "Table style: Orange grid", InTable, [], "trgo";
        "editor.table.style.red-header", "Table style: Red header", InTable, [], "trhr";
        "editor.table.style.red-stripes", "Table style: Red stripes", InTable, [], "trsr";
        "editor.table.style.red-lines", "Table style: Red lines", InTable, [], "trlr";
        "editor.table.style.red-grid", "Table style: Red grid", InTable, [], "trgr";
        "editor.table.style.purple-header", "Table style: Purple header", InTable, [], "trhp";
        "editor.table.style.purple-stripes", "Table style: Purple stripes", InTable, [], "trsp";
        "editor.table.style.purple-lines", "Table style: Purple lines", InTable, [], "trlp";
        "editor.table.style.purple-grid", "Table style: Purple grid", InTable, [], "trgp";
    }
    CharacterStyle {
        "editor.character.choose", "Character style…", HasChapter, ["Mod+Alt+K"], "ftt";
        "editor.character.apply.emphasis", "Emphasis", HasStyle, [], "fte";
        "editor.character.apply.strong", "Strong", HasStyle, [], "fts";
        "editor.character.apply.code", "Code", HasStyle, [], "ftc";
        "editor.character.none", "No character style", HasCharacterStyle, [], "ftn";
    }
    Edit {
        "editor.paragraph.moveUp", "Move paragraph up", CanMoveParagraph, ["Alt+Shift+Up"], "eK";
        "editor.paragraph.moveDown", "Move paragraph down", CanMoveParagraph, ["Alt+Shift+Down"], "eJ";
        "editor.section.moveUp", "Move section up", CanMoveSectionUp, ["Alt+Shift+Up"], "ou";
        "editor.section.moveDown", "Move section down", CanMoveSectionDown, ["Alt+Shift+Down"], "od";
    }
    Chapters {
        "workspace.newChapter", "New chapter", Always, ["Mod+N"], "cn";
        "workspace.newContents", "New contents chapter", Always, [], "ct";
        "workspace.renameChapter", "Rename chapter…", HasChapter, ["F2"], "cr";
        "workspace.duplicateChapter", "Duplicate chapter", HasChapter, [], "cu";
        "workspace.moveChapterUp", "Move chapter up", CanMoveChapterUp, [], "cK";
        "workspace.moveChapterDown", "Move chapter down", CanMoveChapterDown, [], "cJ";
        "workspace.chapterDetails", "Chapter details…", HasChapter, ["Mod+Alt+I"], "ca";
        "workspace.closeChapter", "Close chapter", HasChapter, ["Mod+W"], "cc";
        "workspace.deleteChapter", "Delete chapter…", HasChapter, ["Mod+Shift+Del"], "cd";
        "workspace.exportChapter", "Export chapter…", HasChapter, ["Mod+Shift+S"], "ce";
        "workspace.importChapter", "Import chapters…", Always, [], "ci";
        "workspace.print", "Print…", HasChapter, [], "cP";
        "workspace.nextChapter", "Next chapter", HasChapters, ["Mod+Tab", "Mod+PgDown"], "cj";
        "workspace.previousChapter", "Previous chapter", HasChapters, ["Mod+Shift+Tab", "Mod+PgUp"], "ck";
        "workspace.chapter1", "Go to chapter 1", HasNumberedChapter, ["Mod+1"], "1";
        "workspace.chapter2", "Go to chapter 2", HasNumberedChapter, ["Mod+2"], "2";
        "workspace.chapter3", "Go to chapter 3", HasNumberedChapter, ["Mod+3"], "3";
        "workspace.chapter4", "Go to chapter 4", HasNumberedChapter, ["Mod+4"], "4";
        "workspace.chapter5", "Go to chapter 5", HasNumberedChapter, ["Mod+5"], "5";
        "workspace.chapter6", "Go to chapter 6", HasNumberedChapter, ["Mod+6"], "6";
        "workspace.chapter7", "Go to chapter 7", HasNumberedChapter, ["Mod+7"], "7";
        "workspace.chapter8", "Go to chapter 8", HasNumberedChapter, ["Mod+8"], "8";
        "workspace.lastChapter", "Go to last chapter", HasChapters, ["Mod+9"], "9";
    }
    Projects {
        "workspace.switchProject", "Open project…", Always, ["Mod+O", "Mod+Alt+P"], "p";
        "workspace.createProject", "Create project…", Always, [], "cp";
        "workspace.openProjectFile", "Open project file…", Always, [], "co";
        "workspace.openFolder", "Open folder as project…", Always, [], "cf";
        "workspace.exportProject", "Export project…", HasChapters, [], "cE";
        "workspace.language", "Project language…", Always, [], "cl";
        "workspace.saveTemplate", "Save look as template…", Always, [], "cw";
        "workspace.applyTemplate", "Apply template…", Always, [], "cW";
        "workspace.importProject", "New project from files…", Always, [], "cI";
        "workspace.importVault", "Import Obsidian vault…", Always, [], "cO";
        "workspace.openSample", "Sample project", Always, [], "cS";
    }
};
