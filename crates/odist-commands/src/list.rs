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
        "app.extensions", "Extensions…", Always, [], "X";
        "app.extensions.vim", "Turn the extension Vim Mode on or off", Always, [], "vV";
        "app.extensions.review", "Turn the extension Review on or off", Always, [], "mR";
        "app.extensions.revisions", "Turn the extension Revisions on or off", Always, [], "vK";
        "app.keyBindings", "Edit the key bindings file", Always, [], "K";
        "app.welcome", "Welcome screen", Always, [], "W";
        "app.about", "About Odist", Always, [], "?";
        "app.checkForUpdates", "Check for updates…", Always, [], "U";
    }
    Document {
        "document.checkpoint", "Save checkpoint", HasChapter, ["Mod+S", "Save"], "w";
    }
    Edit {
        "editor.undo", "Undo", CanUndo, ["Mod+Z", "Alt+Backspace", "Undo"], "u";
        "editor.redo", "Redo", CanRedo, ["Mod+Y", "Alt+Shift+Backspace", "Mod+Shift+Z", "Redo"], "r";
        "editor.revision.create", "Create a revision", HasRevisions, ["Mod+Alt+R"], "er";
        "editor.revision.show", "Revisions…", HasRevisions, ["Mod+Alt+Shift+R"], "eR";
        "editor.comment.add", "Add a comment", HasChapter, ["Mod+Alt+N"], "ma";
        "editor.comment.answer", "Answer the comment", OnComment, ["Mod+Alt+Enter"], "mr";
        "editor.comment.change", "Change the comment", OnComment, [], "mc";
        "editor.comment.resolve", "Resolve the comment or open it again", OnComment, [], "mx";
        "editor.comment.delete", "Delete the comment", OnComment, [], "md";
        "editor.comment.next", "Next comment", HasComments, ["Mod+Alt+PgDown"], "mn";
        "editor.comment.previous", "Previous comment", HasComments, ["Mod+Alt+PgUp"], "mp";
        "editor.selectAll", "Select all", HasChapter, ["Mod+A"], "ea";
        "editor.copy", "Copy", HasSelection, ["Mod+C", "Mod+Ins", "Copy"], "ec";
        "editor.cut", "Cut", HasSelection, ["Mod+X", "Shift+Del", "Cut"], "ex";
        "editor.paste", "Paste", HasChapter, ["Mod+V", "Shift+Ins", "Paste"], "ep";
        "editor.pasteOriginal", "Paste with the original look", HasChapter, ["Mod+Alt+V"], "eo";
        "editor.pastePlain", "Paste without formatting", HasChapter, ["Mod+Shift+V"], "eP";
        "editor.pasteKeepsLook.toggle", "Keep the original look when pasting", Always, [], "ek";
        "editor.lineBreak", "Insert line break", CanType, ["Shift+Enter"], "el";
        "editor.find", "Find", HasChapter, ["Mod+F"], "/";
        "editor.replace", "Find and replace", HasChapter, ["Mod+H"], "R";
        "editor.findNext", "Next match", HasSearchPattern, ["F3"], "en";
        "editor.findPrevious", "Previous match", HasSearchPattern, ["Shift+F3"], "eN";
    }
    Navigation {
        "palette.navigate", "Go to chapter", Always, ["Mod+P"], " ";
        "palette.commands", "Show all commands", Always, ["Mod+Shift+P"], ":";
        "palette.headings", "Go to heading", Always, ["Mod+Shift+O"], "h";
        "editor.link.open", "Open the link", OnLink, ["Alt+Enter"], "ko";
        "editor.column.next", "Go to the column on the right", HasChapter, ["Alt+Right"], "gl";
        "editor.column.previous", "Go to the column on the left", HasChapter, ["Alt+Left"], "gh";
        "view.outline.focus", "Go to the outline", Always, ["Mod+Alt+O"], "oo";
    }
    Window {
        "window.minimize", "Minimize window", Always, [], "vn";
        "window.toggleMaximized", "Maximize or restore window", Always, [], "vx";
    }
    View {
        "view.outline.toggle", "Show or hide the outline", Always, [], "os";
        "view.sidebar.toggle", "Show or hide the chapters sidebar", Always, ["Mod+Shift+F"], "cs";
        "view.pageSetup.toggle", "Show or hide the settings panel (page setup, text, table)", Always, ["Mod+Alt+Shift+L"], "vs";
        "view.pageSetup.reset", "Reset the page setup to its defaults", HasChangedPageSetup, [], "vR";
        "view.sidebar.wider", "Make the chapters sidebar wider", HasSidebar, [], "v>";
        "view.sidebar.narrower", "Make the chapters sidebar narrower", HasSidebar, [], "v<";
        "view.pageSetup.wider", "Make the settings panel wider", HasSettingsPanel, [], "v}";
        "view.pageSetup.narrower", "Make the settings panel narrower", HasSettingsPanel, [], "v{";
        "view.panels.resetWidths", "Reset the widths of the sidebar and the settings panel", HasOwnPanelWidths, [], "vW";
        "view.menuBar.toggle", "Show or hide the menu bar", ShowsBars, ["Mod+Shift+M"], "vm";
        "view.statusBar.toggle", "Show or hide the status bar", ShowsBars, ["Mod+Shift+B"], "vb";
        "view.systemTitleBar.toggle", "Use the system title bar", Always, [], "vT";
        "view.distractionFree.toggle", "Distraction-free mode", Always, ["F11"], "vz";
        "view.theme.toggle", "Switch between dark and light theme", Always, ["Mod+Shift+D"], "vd";
        "view.theme.system", "Use the system's light or dark theme", Always, [], "vD";
        "view.palette.odist", "Colour scheme: Odist", Always, [], "vCs";
        "view.palette.nord", "Colour scheme: Nord", Always, [], "vCn";
        "view.palette.solarized", "Colour scheme: Solarized", Always, [], "vCo";
        "view.palette.gruvbox", "Colour scheme: Gruvbox", Always, [], "vCg";
        "view.palette.rosepine", "Colour scheme: Rosé Pine", Always, [], "vCr";
        "view.whitePages.toggle", "White pages in the dark theme (print colours)", HasDarkPages, ["Mod+Alt+Shift+P"], "vw";
        "view.pageless.toggle", "Pageless layout", HasChapter, ["Mod+Alt+L"], "vp";
        "view.footnotesOnPages.toggle", "Footnotes at the bottom of the page", HasPages, [], "vF";
        "view.centerPages", "Centre the pages", HasChapter, ["Mod+Alt+C"], "vc";
        "view.zoomIn", "Zoom in", CanZoomIn, ["Mod+=", "Mod++", "Mod+Shift++"], "v+";
        "view.zoomOut", "Zoom out", CanZoomOut, ["Mod+-", "Mod+_"], "v-";
        "view.zoomReset", "Actual size", Always, ["Mod+0"], "v0";
        "view.zoomFitWidth", "Zoom to page width", HasPages, ["Mod+Alt+0"], "v=";
        "view.lineNumbers.toggle", "Show or hide line numbers", Always, ["Mod+Shift+N"], "vl";
        "view.relativeLineNumbers.toggle", "Relative line numbers in Vim mode", HasVim, ["Mod+Alt+Shift+N"], "vr";
        "view.paragraphBars.toggle", "Show or hide paragraph bars", Always, [], "v|";
        "view.whichKey.toggle", "Show or hide Vim key hints", HasVim, ["Mod+Alt+Shift+K"], "vh";
        "view.vimDisplayLines.toggle", "j and k go by lines on the screen in Vim mode", HasVim, [], "vj";
        "view.comments.toggle", "Show or hide comments", HasReview, [], "ms";
        "view.resolvedComments.toggle", "Show or hide resolved comments", HasReview, [], "mS";
        "view.tableGuides.toggle", "Show or hide guides in tables without borders", Always, [], "vg";
        "view.tableSettings.automatic", "Show table settings while the cursor is in a table", Always, [], "vt";
        "view.panelFollowsCursor.toggle", "Settings panel follows the cursor", Always, [], "vf";
        "view.split.right", "Split to the right", HasRoomForSplit, ["Mod+Alt+Right"], "Sv";
        "view.split.down", "Split downwards", HasRoomForSplit, ["Mod+Alt+Down"], "Ss";
        "view.split.next", "Go to the next split", HasSplits, ["F6"], "Sw";
        "view.split.previous", "Go to the previous split", HasSplits, ["Shift+F6"], "Sp";
        "view.split.focusLeft", "Go to the split on the left", HasSplitLeft, [], "Sh";
        "view.split.focusRight", "Go to the split on the right", HasSplitRight, [], "Sl";
        "view.split.focusUp", "Go to the split above", HasSplitAbove, [], "Sk";
        "view.split.focusDown", "Go to the split below", HasSplitBelow, [], "Sj";
        "view.split.wider", "Make the split wider", HasSplitsSideBySide, [], "S>";
        "view.split.narrower", "Make the split narrower", HasSplitsSideBySide, [], "S<";
        "view.split.taller", "Make the split taller", HasSplitsAboveEachOther, [], "S+";
        "view.split.shorter", "Make the split shorter", HasSplitsAboveEachOther, [], "S-";
        "view.split.equalize", "Make the splits equally large", HasSplits, [], "S=";
        "view.split.close", "Close the split", HasSplits, ["Mod+Shift+W"], "Sc";
        "view.split.only", "Close the other splits", HasSplits, [], "So";
    }
    Editor {
        "editor.vim.toggle", "Turn Vim mode on or off", Always, ["Mod+Alt+Shift+V"], "vv";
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
        "editor.styles.edit", "Edit styles", Always, ["Mod+Alt+S"], "se";
        "editor.style.update", "Update style to match text", HasChapter, ["Mod+Alt+U"], "su";
        "editor.style.reset", "Reset the style to its defaults", HasChangedStyle, [], "sr";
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
        "editor.format.font", "Font", HasChapter, ["Mod+Alt+F"], "ff";
        "editor.format.size", "Text size", HasChapter, [], "fz";
        "editor.link.remove", "Remove the link", OnLink, [], "kr";
    }
    Paragraph {
        "editor.align.start", "Align left", HasChapter, ["Mod+Shift+L"], "al";
        "editor.align.center", "Centre", HasChapter, ["Mod+Shift+E"], "ac";
        "editor.align.end", "Align right", HasChapter, ["Mod+Shift+R"], "ar";
        "editor.align.justify", "Justify", HasChapter, ["Mod+Shift+J"], "aj";
        "editor.paragraph.indent", "Indent more", HasChapter, ["Mod+M"], "ai";
        "editor.paragraph.outdent", "Indent less", HasChapter, ["Mod+Alt+M"], "ao";
        "editor.paragraph.keepWithNext", "Keep on the same page as the next paragraph", HasChapter, [], "ak";
        "editor.paragraph.clear", "Clear the paragraph's own spacing and indents", HasChapter, [], "ax";
        "editor.columns.0", "Automatic columns (style or page setup)", HasChapter, [], "a0";
        "editor.columns.1", "One column (full width)", HasChapter, [], "a1";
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
        "editor.callout.color", "Colour of the box…", InBox, [], "bc";
        "editor.callout.label", "Label of the box…", InBox, [], "bl";
        "editor.callout.remove", "Unbox, keep the text", InBox, [], "bu";
        "editor.callout.paragraphBefore", "Paragraph above the box", InBox, [], "ba";
        "editor.callout.paragraphAfter", "Paragraph below the box", InBox, [], "bb";
        "editor.callout.styles", "Edit box styles", Always, [], "be";
    }
    Footnote {
        "editor.footnote.insert", "Footnote", CanHoldFootnote, [], "if";
        "editor.footnote.follow", "Go to the footnote or back to the text", CanFollowFootnote, [], "ig";
    }
    Image {
        "editor.image.insert", "Image…", HasChapter, [], "ii";
        "editor.image.insertInText", "Image in the text…", HasChapter, [], "it";
        "editor.image.caption", "Caption below the image", OnBlockImage, [], "iC";
        "editor.image.describe", "Describe the image…", OnImage, [], "id";
        "editor.image.wider", "Wider image", OnImage, [], "iw";
        "editor.image.narrower", "Narrower image", OnImage, [], "in";
        "editor.image.half", "Half the width of the text", OnBlockImage, [], "iH";
        "editor.image.full", "Full width of the text", OnBlockImage, [], "iF";
        "editor.image.original", "Original size", OnBlockImage, [], "io";
        "editor.image.textHigh", "As high as the text", OnInlineImage, [], "ih";
        "editor.image.centered", "Centred on the text", OnInlineImage, [], "iv";
        "editor.image.move", "Move between the text and a line of its own", OnImage, [], "im";
    }
    Insert {
        "editor.link.edit", "Link…", CanHoldLink, ["Mod+K"], "kk";
        "editor.horizontalLine.insert", "Horizontal line", HasChapter, [], "i-";
        "editor.extensionBlock.insert", "Block…", HasExtensionBlocks, [], "ix";
        "editor.extensionBlock.remove", "Remove the block", InExtensionBlock, [], "iX";
        "editor.extensionBlock.styles", "Edit block styles", Always, [], "iS";
        "editor.break.page", "Page break", CanHoldBreak, ["Mod+Enter"], "ip";
        "editor.break.section", "Section break, new page", CanHoldBreak, [], "is";
        "editor.break.continuous", "Continuous section break", CanHoldBreak, [], "ic";
        "editor.break.remove", "Remove break", HasBreak, [], "ir";
    }
    List {
        "editor.list.number", "Numbered list", HasChapter, ["Mod+Shift+7"], "ln";
        "editor.list.bullet", "Bulleted list", HasChapter, ["Mod+Shift+8"], "lb";
        "editor.list.task", "Task list", HasChapter, ["Mod+Shift+9"], "lt";
        "editor.list.continuation", "Paragraph without a marker", HasChapter, [], "lp";
        "editor.list.check", "Tick or untick task", OnTask, ["Alt+Enter"], "lx";
        "editor.list.indent", "Move list item one level in", CanIndentListItem, [], "li";
        "editor.list.outdent", "Move list item one level out", CanOutdentListItem, [], "lo";
        "editor.list.restart", "Start numbering at 1", OnNumberedItem, [], "lr";
        "editor.list.continue", "Continue the numbering", OnNumberedItem, [], "lc";
    }
    Table {
        "editor.table.insert", "Insert table", CanHoldTable, ["Mod+Alt+T"], "tn";
        "editor.table.insertSized", "Insert table with a chosen size", CanHoldTable, [], "tN";
        "editor.table.pasteNested", "Paste as a table inside this cell", CanNestTable, [], "tip";
        "editor.table.fromText", "Turn paragraphs into a table", CanBecomeTable, [], "tof";
        "editor.table.rowAbove", "Insert row above", InTable, [], "tia";
        "editor.table.rowBelow", "Insert row below", InTable, [], "tib";
        "editor.table.columnBefore", "Insert column to the left", InTable, [], "til";
        "editor.table.columnAfter", "Insert column to the right", InTable, [], "tir";
        "editor.table.duplicateRow", "Duplicate row", InTable, [], "tid";
        "editor.table.duplicateColumn", "Duplicate column", InTable, [], "tiD";
        "editor.table.moveRowUp", "Move row up", InTable, ["Alt+Shift+Up"], "tmu";
        "editor.table.moveRowDown", "Move row down", InTable, ["Alt+Shift+Down"], "tmd";
        "editor.table.moveColumnLeft", "Move column left", InTable, ["Alt+Shift+Left"], "tml";
        "editor.table.moveColumnRight", "Move column right", InTable, ["Alt+Shift+Right"], "tmr";
        "editor.table.deleteRow", "Delete row", InTable, [], "tdr";
        "editor.table.deleteColumn", "Delete column", InTable, [], "tdc";
        "editor.table.delete", "Delete table", InTable, [], "tdt";
        "editor.table.toText", "Turn table into paragraphs", InTable, [], "tot";
        "editor.table.selectCell", "Select cell", InTable, [], "tss";
        "editor.table.selectRow", "Select row", InTable, [], "tsr";
        "editor.table.selectColumn", "Select column", InTable, [], "tsc";
        "editor.table.selectTable", "Select table", InTable, [], "tst";
        "editor.table.headerRow", "Repeat header row on every page", InTable, [], "tlh";
        "editor.table.distributeColumns", "Make columns equally wide", InTable, [], "tw=";
        "editor.table.distributeRows", "Make rows equally tall", InTable, [], "tw-";
        "editor.table.resetSizes", "Reset table sizes", InTable, [], "twr";
        "editor.table.fitContent", "Fit table to its content", InTable, [], "twc";
        "editor.table.fitPage", "Fit table to the page width", InTable, [], "twp";
        "editor.table.placeLeft", "Place table on the left", InTable, [], "tal";
        "editor.table.placeCenter", "Place table in the centre", InTable, [], "tac";
        "editor.table.placeRight", "Place table on the right", InTable, [], "tar";
        "editor.table.rowBreaks", "Let rows break across pages", InTable, [], "twb";
        "editor.table.divide", "Split cell into rows and columns", InTable, [], "tcd";
        "editor.table.formula", "Formula in this cell", InTable, [], "tcf";
        "editor.table.properties", "Show or hide table settings", InTable, [], "tp";
        "editor.table.look", "Borders and shading", InTable, [], "tb";
        "editor.table.styles", "Choose a table style", InTable, [], "tt";
        "editor.table.totalRow", "Total row on or off", InTable, [], "tlt";
        "editor.table.stripedRows", "Striped rows on or off", InTable, [], "tls";
        "editor.table.stripedColumns", "Striped columns on or off", InTable, [], "tlc";
        "editor.table.firstColumn", "Emphasized first column on or off", InTable, [], "tlf";
        "editor.table.lastColumn", "Emphasized last column on or off", InTable, [], "tll";
        "editor.table.merge", "Merge cells", CanMergeCells, [], "tcm";
        "editor.table.split", "Split merged cell", CanSplitCell, [], "tcs";
        "editor.table.sortAscending", "Sort rows by this column, A to Z", CanSortRows, [], "toa";
        "editor.table.sortDescending", "Sort rows by this column, Z to A", CanSortRows, [], "tod";
        "editor.table.sum", "Add up the numbers above or to the left", CanHoldFormula, [], "tc+";
        "editor.table.caption", "Table caption", HasTable, [], "tC";
        "editor.table.splitTable", "Split table above this row", CanSplitTable, [], "tos";
        "editor.table.joinTables", "Join with the table below", CanJoinTables, [], "toj";
        "editor.table.alignTop", "Align cell text to the top", InTable, [], "tct";
        "editor.table.alignMiddle", "Align cell text to the middle", InTable, [], "tcc";
        "editor.table.alignBottom", "Align cell text to the bottom", InTable, [], "tcb";
        "editor.table.textAcross", "Cell text runs across", InTable, [], "tca";
        "editor.table.textUp", "Cell text runs upwards", InTable, [], "tcu";
        "editor.table.textDown", "Cell text runs downwards", InTable, [], "tcn";
        "editor.table.borders.all", "All borders", InTable, [], "tla";
        "editor.table.borders.outer", "Outer borders only", InTable, [], "tlo";
        "editor.table.borders.horizontal", "Horizontal borders only", InTable, [], "tlr";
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
        "editor.section.moveUp", "Move section up", CanMoveSectionUp, ["Alt+Shift+Up"], "ou";
        "editor.section.moveDown", "Move section down", CanMoveSectionDown, ["Alt+Shift+Down"], "od";
    }
    Chapters {
        "workspace.newChapter", "New chapter", Always, ["Mod+N"], "cn";
        "workspace.renameChapter", "Rename chapter…", HasChapter, ["F2"], "cr";
        "workspace.duplicateChapter", "Duplicate chapter", HasChapter, [], "cu";
        "workspace.chapterDetails", "Chapter details…", HasChapter, ["Mod+Alt+I"], "ca";
        "workspace.closeChapter", "Close chapter", HasChapter, ["Mod+W"], "cc";
        "workspace.deleteChapter", "Delete chapter…", HasChapter, ["Mod+Shift+Del"], "cd";
        "workspace.exportChapter", "Export chapter…", HasChapter, [], "ce";
        "workspace.importChapter", "Import chapters…", Always, [], "ci";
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
        "workspace.switchProject", "Open or create a project", Always, ["Mod+Alt+P"], "p";
        "workspace.createProject", "Create project…", Always, [], "cp";
        "workspace.openFolder", "Open a folder as a project…", Always, [], "cf";
        "workspace.exportProject", "Export project…", HasChapters, [], "cE";
        "workspace.language", "Language of the project…", Always, [], "cl";
        "workspace.openSample", "Open a new copy of the sample project", Always, [], "cS";
    }
};
