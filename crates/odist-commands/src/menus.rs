use crate::command::Condition::{
    HasExtensionBlocks, HasReview, HasRevisions, HasTags, HasTtrpg, HasVim, InExtensionBlock,
    InTable, OnChange, OnComment, OnContents, OnImage, OnLink, OnUnknownWord,
};
use crate::menu::MenuItem::{Part, Separator};
use crate::menu::Shown::{Unless, When};
use crate::menu::{Menu, MenuEntry, MenuItem, Submenu};

const fn menu(title: &'static str, items: &'static [MenuItem]) -> Menu {
    Menu {
        title,
        items,
        stays_open: false,
    }
}

const fn submenu(label: &'static str, items: &'static [MenuItem]) -> MenuItem {
    MenuItem::Submenu(Submenu { label, items })
}

const fn entry(command: &'static str) -> MenuItem {
    MenuItem::Entry(MenuEntry {
        command,
        own_label: None,
        is_switch: false,
        needs_switched_on: &[],
    })
}

const fn switch(command: &'static str) -> MenuItem {
    MenuItem::Entry(MenuEntry {
        command,
        own_label: None,
        is_switch: true,
        needs_switched_on: &[],
    })
}

impl MenuItem {
    const fn named(self, label: &'static str) -> Self {
        match self {
            Self::Entry(entry) => Self::Entry(MenuEntry {
                own_label: Some(label),
                ..entry
            }),
            other => other,
        }
    }

    const fn while_on(self, switches: &'static [&'static str]) -> Self {
        match self {
            Self::Entry(entry) => Self::Entry(MenuEntry {
                needs_switched_on: switches,
                ..entry
            }),
            other => other,
        }
    }
}

const LINK: &[MenuItem] = &[
    entry("editor.link.edit"),
    entry("editor.link.open"),
    entry("editor.link.remove"),
];
const IMAGE: &[MenuItem] = &[
    entry("editor.image.caption"),
    entry("editor.image.describe"),
    Separator,
    entry("editor.image.wider"),
    entry("editor.image.narrower"),
    entry("editor.image.half"),
    entry("editor.image.full"),
    entry("editor.image.original"),
    Separator,
    entry("editor.image.textHigh"),
    switch("editor.image.centered"),
    entry("editor.image.move"),
    Separator,
    entry("editor.image.properties"),
];
const CONTENTS: &[MenuItem] = &[
    entry("editor.contents.open"),
    Separator,
    switch("editor.contents.project"),
    switch("editor.contents.chapterTitles"),
    switch("editor.contents.pageNumbers"),
    entry("editor.contents.moreLevels"),
    entry("editor.contents.fewerLevels"),
    Separator,
    entry("editor.contents.properties"),
];
pub const MENUS: &[Menu] = &[
    menu(
        "Odist",
        &[
            entry("app.about"),
            entry("app.checkForUpdates").named("Update"),
            Separator,
            entry("app.preferences"),
            entry("app.keyBindings"),
            entry("app.extensions"),
            submenu(
                "Preferences file",
                &[
                    entry("app.preferences.export").named("Export…"),
                    entry("app.preferences.import").named("Import…"),
                ],
            ),
            Separator,
            entry("app.quit"),
        ],
    ),
    menu(
        "File",
        &[
            entry("workspace.newChapter"),
            entry("workspace.newContents"),
            submenu(
                "Chapter",
                &[
                    entry("workspace.renameChapter"),
                    entry("workspace.duplicateChapter"),
                    entry("workspace.chapterDetails"),
                    Separator,
                    entry("workspace.moveChapterUp"),
                    entry("workspace.moveChapterDown"),
                    Separator,
                    entry("workspace.deleteChapter"),
                ],
            ),
            entry("workspace.closeChapter"),
            Separator,
            entry("workspace.importChapter"),
            submenu(
                "Export",
                &[
                    entry("workspace.exportChapter").named("Chapter…"),
                    entry("workspace.exportProject").named("Project…"),
                ],
            ),
            entry("workspace.print"),
            submenu(
                "Template",
                &[
                    entry("workspace.saveTemplate"),
                    entry("workspace.applyTemplate"),
                ],
            ),
            Separator,
            entry("workspace.switchProject"),
            entry("workspace.createProject"),
            submenu(
                "Open project from",
                &[
                    entry("workspace.openProjectFile").named("Project file…"),
                    entry("workspace.openFolder").named("Folder…"),
                ],
            ),
            submenu(
                "Import project",
                &[
                    entry("workspace.importProject").named("From files…"),
                    entry("workspace.importVault").named("Obsidian vault…"),
                ],
            ),
            Separator,
            entry("app.welcome"),
            entry("document.checkpoint"),
        ],
    ),
    menu(
        "Edit",
        &[
            entry("editor.undo"),
            entry("editor.redo"),
            Separator,
            entry("editor.cut"),
            entry("editor.copy"),
            entry("editor.paste"),
            submenu(
                "Paste as",
                &[
                    entry("editor.pasteOriginal").named("Original look"),
                    entry("editor.pastePlain").named("Text only"),
                    Separator,
                    switch("editor.pasteKeepsLook.toggle"),
                ],
            ),
            entry("editor.selectAll"),
            Separator,
            entry("editor.find"),
            entry("editor.replace"),
            entry("editor.findInProject"),
            submenu(
                "Go to",
                &[
                    entry("editor.place.back"),
                    entry("editor.place.forward"),
                    Separator,
                    entry("palette.navigate"),
                    entry("palette.headings"),
                    entry("view.outline.focus"),
                    entry("view.minimap.focus"),
                    entry("view.links.focus"),
                ],
            ),
            entry("palette.commands"),
            Separator,
            submenu(
                "Move",
                &[
                    entry("editor.paragraph.moveUp").named("Paragraph up"),
                    entry("editor.paragraph.moveDown").named("Paragraph down"),
                    Separator,
                    entry("editor.section.moveUp").named("Section up"),
                    entry("editor.section.moveDown").named("Section down"),
                ],
            ),
            Part(When(HasReview), COMMENTS),
            Part(When(HasReview), CHANGES),
            Part(When(HasRevisions), &[submenu("Revisions", REVISIONS)]),
            Part(When(HasTtrpg), &[entry("editor.extensionBlock.list")]),
            Part(When(HasTags), &[entry("editor.tag.list")]),
        ],
    ),
    menu(
        "View",
        &[
            switch("view.sidebar.toggle"),
            switch("view.outline.toggle"),
            switch("view.minimap.toggle"),
            switch("view.links.toggle"),
            switch("view.pageSetup.toggle"),
            submenu(
                "Panel options",
                &[
                    switch("view.panelFollowsCursor.toggle"),
                    switch("view.tableSettings.automatic"),
                    Separator,
                    entry("view.sidebar.wider"),
                    entry("view.sidebar.narrower"),
                    entry("view.pageSetup.wider"),
                    entry("view.pageSetup.narrower"),
                    Separator,
                    entry("view.panels.resetWidths"),
                ],
            ),
            submenu(
                "Bars",
                &[
                    switch("view.menuBar.toggle"),
                    switch("view.toolbar.toggle"),
                    switch("view.statusBar.toggle"),
                ],
            ),
            switch("view.distractionFree.toggle"),
            Separator,
            submenu(
                "Pages",
                &[
                    switch("view.pageless.toggle"),
                    switch("view.facingPages.toggle"),
                    switch("view.firstPageAlone.toggle").while_on(&["view.facingPages.toggle"]),
                    switch("view.footnotesOnPages.toggle"),
                    switch("view.whitePages.toggle"),
                    Separator,
                    entry("view.centerPages"),
                ],
            ),
            submenu(
                "Marks and guides",
                &[
                    switch("view.lineNumbers.toggle"),
                    switch("view.paragraphBars.toggle"),
                    switch("view.tableGuides.toggle"),
                    switch("view.spelling.toggle"),
                    Part(When(HasReview), SHOWN_COMMENTS),
                ],
            ),
            submenu(
                "Zoom",
                &[
                    entry("view.zoomIn"),
                    entry("view.zoomOut"),
                    entry("view.zoomReset"),
                    entry("view.zoomFitWidth"),
                ],
            ),
            submenu(
                "Split view",
                &[
                    entry("view.split.right"),
                    entry("view.split.down"),
                    entry("view.split.next"),
                    Separator,
                    entry("view.split.wider"),
                    entry("view.split.narrower"),
                    entry("view.split.taller"),
                    entry("view.split.shorter"),
                    entry("view.split.equalize"),
                    Separator,
                    entry("view.split.close"),
                    entry("view.split.only"),
                ],
            ),
            Separator,
            switch("view.theme.toggle"),
            switch("view.theme.system"),
            submenu(
                "Colour scheme",
                &[
                    switch("view.palette.odist").named("Odist"),
                    switch("view.palette.steelblue").named("Steel Blue"),
                    switch("view.palette.sapphire").named("Sapphire"),
                    switch("view.palette.nord").named("Nord"),
                    switch("view.palette.solarized").named("Solarized"),
                    switch("view.palette.gruvbox").named("Gruvbox"),
                    switch("view.palette.rosepine").named("Rosé Pine"),
                    switch("view.palette.oxocarbon").named("Oxocarbon"),
                    switch("view.palette.naysayer").named("Naysayer"),
                    switch("view.palette.vague").named("Vague"),
                    switch("view.palette.catppuccin").named("Catppuccin"),
                    switch("view.palette.everforest").named("Everforest"),
                    switch("view.palette.kanagawa").named("Kanagawa"),
                    switch("view.palette.contrast").named("High contrast"),
                    switch("view.palette.warmcontrast").named("Warm contrast"),
                    Separator,
                    switch("view.metallicColors.toggle"),
                ],
            ),
            submenu(
                "Accent colour",
                &[
                    switch("view.accent.scheme").named("Like the scheme"),
                    switch("view.accent.blue").named("Blue"),
                    switch("view.accent.teal").named("Teal"),
                    switch("view.accent.green").named("Green"),
                    switch("view.accent.yellow").named("Yellow"),
                    switch("view.accent.orange").named("Orange"),
                    switch("view.accent.red").named("Red"),
                    switch("view.accent.pink").named("Pink"),
                    switch("view.accent.purple").named("Purple"),
                    switch("view.accent.own").named("Your own…"),
                ],
            ),
            submenu(
                "Cursor",
                &[
                    switch("view.cursor.line").named("Line"),
                    switch("view.cursor.block").named("Block"),
                    switch("view.cursor.underline").named("Underline"),
                    Separator,
                    switch("view.cursor.thin").named("Thin"),
                    switch("view.cursor.normal").named("Normal"),
                    switch("view.cursor.thick").named("Thick"),
                    Separator,
                    switch("view.cursor.accent").named("Accent colour"),
                    switch("view.cursor.text").named("Text colour"),
                    switch("view.cursor.own").named("Your own colour…"),
                    Separator,
                    switch("view.cursorBlinks.toggle").named("Blinking"),
                ],
            ),
            submenu(
                "Interface",
                &[
                    entry("view.interfaceFont"),
                    Separator,
                    switch("view.interfaceSize.small"),
                    switch("view.interfaceSize.normal"),
                    switch("view.interfaceSize.large"),
                    switch("view.interfaceSize.veryLarge"),
                    switch("view.interfaceSize.largest"),
                    Separator,
                    switch("view.interfaceStyle.standard"),
                    switch("view.interfaceStyle.blocky"),
                    switch("view.interfaceStyle.round"),
                    switch("view.compact.toggle"),
                    switch("view.strongBorders.toggle"),
                    Separator,
                    switch("view.background.solid"),
                    switch("view.background.tinted"),
                    switch("view.background.translucent"),
                    Separator,
                    switch("view.transparency.low"),
                    switch("view.transparency.medium"),
                    switch("view.transparency.high"),
                    switch("view.transparency.highest"),
                ],
            ),
        ],
    ),
    menu(
        "Insert",
        &[
            entry("editor.table.insertSized").named("Table…"),
            entry("editor.table.fromText"),
            Separator,
            submenu("Link", LINK),
            entry("editor.footnote.insert"),
            entry("editor.footnote.follow"),
            Separator,
            entry("editor.image.insert"),
            entry("editor.image.insertInText"),
            submenu("Selected image", IMAGE),
            Separator,
            entry("editor.callout.choose"),
            submenu(
                "Selected box",
                &[
                    entry("editor.callout.color"),
                    entry("editor.callout.label"),
                    Separator,
                    entry("editor.callout.paragraphBefore"),
                    entry("editor.callout.paragraphAfter"),
                    Separator,
                    entry("editor.callout.remove"),
                    entry("editor.callout.properties"),
                    entry("editor.callout.styles"),
                ],
            ),
            Part(
                When(HasExtensionBlocks),
                &[
                    entry("editor.extensionBlock.insert"),
                    entry("editor.extensionBlock.styles"),
                ],
            ),
            Part(
                When(InExtensionBlock),
                &[entry("editor.extensionBlock.remove")],
            ),
            Separator,
            entry("editor.contents.insert"),
            submenu("Selected contents", CONTENTS),
            Separator,
            entry("editor.horizontalLine.insert"),
            submenu(
                "Breaks",
                &[
                    entry("editor.lineBreak"),
                    entry("editor.break.page"),
                    entry("editor.break.section").named("Section on a new page"),
                    entry("editor.break.continuous").named("Section on the same page"),
                    Separator,
                    entry("editor.break.remove"),
                ],
            ),
        ],
    ),
    menu(
        "Format",
        &[
            submenu(
                "Paragraph style",
                &[
                    entry("editor.style.apply.body"),
                    entry("editor.style.apply.title"),
                    entry("editor.style.apply.subtitle"),
                    entry("editor.style.apply.heading1"),
                    entry("editor.style.apply.heading2"),
                    entry("editor.style.apply.heading3"),
                    entry("editor.style.apply.caption"),
                    switch("editor.style.apply.quote"),
                    Separator,
                    entry("editor.style.update"),
                ],
            ),
            submenu(
                "Character style",
                &[
                    switch("editor.character.apply.emphasis"),
                    switch("editor.character.apply.strong"),
                    switch("editor.character.apply.code"),
                    Separator,
                    entry("editor.character.choose").named("All character styles…"),
                    entry("editor.character.none"),
                ],
            ),
            entry("editor.styles.edit"),
            Separator,
            entry("editor.format.font"),
            switch("editor.format.bold"),
            switch("editor.format.italic"),
            switch("editor.format.underline"),
            submenu(
                "More text formatting",
                &[
                    switch("editor.format.strikethrough"),
                    switch("editor.format.superscript"),
                    switch("editor.format.subscript"),
                    Separator,
                    switch("editor.format.allCaps"),
                    switch("editor.format.smallCaps"),
                    Separator,
                    entry("editor.format.size"),
                    Separator,
                    entry("editor.format.clear"),
                ],
            ),
            submenu(
                "Text colour and highlight",
                &[
                    switch("editor.format.color.grey"),
                    switch("editor.format.color.red"),
                    switch("editor.format.color.orange"),
                    switch("editor.format.color.yellow"),
                    switch("editor.format.color.green"),
                    switch("editor.format.color.blue"),
                    switch("editor.format.color.purple"),
                    switch("editor.format.color.none"),
                    Separator,
                    switch("editor.format.highlight.grey"),
                    switch("editor.format.highlight.red"),
                    switch("editor.format.highlight.orange"),
                    switch("editor.format.highlight.yellow"),
                    switch("editor.format.highlight.green"),
                    switch("editor.format.highlight.blue"),
                    switch("editor.format.highlight.purple"),
                    switch("editor.format.highlight.none"),
                ],
            ),
            Separator,
            submenu(
                "Alignment and indents",
                &[
                    switch("editor.align.start"),
                    switch("editor.align.center"),
                    switch("editor.align.end"),
                    switch("editor.align.justify"),
                    Separator,
                    entry("editor.paragraph.indent"),
                    entry("editor.paragraph.outdent"),
                    switch("editor.paragraph.keepWithNext"),
                    entry("editor.paragraph.clear"),
                ],
            ),
            submenu(
                "Lists",
                &[
                    switch("editor.list.bullet"),
                    switch("editor.list.number"),
                    switch("editor.list.task"),
                    switch("editor.list.continuation"),
                    Separator,
                    entry("editor.list.indent"),
                    entry("editor.list.outdent"),
                    Separator,
                    entry("editor.list.check"),
                    entry("editor.list.restart"),
                    entry("editor.list.continue"),
                ],
            ),
            submenu(
                "Columns",
                &[
                    switch("editor.columns.0").named("Automatic"),
                    switch("editor.columns.1"),
                    switch("editor.columns.2"),
                    switch("editor.columns.3"),
                ],
            ),
        ],
    ),
    menu(
        "Table",
        &[
            entry("editor.table.insertSized"),
            entry("editor.table.fromText"),
            Separator,
            submenu("Insert row or column", TABLE_INSERT),
            submenu(
                "Select",
                &[
                    entry("editor.table.selectCell"),
                    entry("editor.table.selectRow"),
                    entry("editor.table.selectColumn"),
                    entry("editor.table.selectTable"),
                ],
            ),
            submenu(
                "Move and duplicate",
                &[
                    entry("editor.table.moveRowUp"),
                    entry("editor.table.moveRowDown"),
                    entry("editor.table.moveColumnLeft"),
                    entry("editor.table.moveColumnRight"),
                    Separator,
                    entry("editor.table.duplicateRow"),
                    entry("editor.table.duplicateColumn"),
                ],
            ),
            submenu("Merge and split", TABLE_CELLS),
            submenu("Delete", TABLE_DELETE),
            Separator,
            submenu(
                "Size and position",
                &[
                    entry("editor.table.properties").named("Exact sizes…"),
                    Separator,
                    entry("editor.table.fitContent"),
                    entry("editor.table.fitPage"),
                    entry("editor.table.distributeColumns"),
                    entry("editor.table.distributeRows"),
                    entry("editor.table.resetSizes"),
                    Separator,
                    switch("editor.table.placeLeft"),
                    switch("editor.table.placeCenter"),
                    switch("editor.table.placeRight"),
                    Separator,
                    switch("editor.table.rowBreaks"),
                ],
            ),
            submenu(
                "Look and borders",
                &[
                    entry("editor.table.styles"),
                    entry("editor.table.look"),
                    switch("editor.table.headerRow"),
                    Separator,
                    entry("editor.table.borders.all"),
                    entry("editor.table.borders.outer"),
                    entry("editor.table.borders.horizontal"),
                    entry("editor.table.borders.none"),
                ],
            ),
            submenu(
                "Shading and cell text",
                &[
                    entry("editor.table.shade.none"),
                    entry("editor.table.shade.grey"),
                    entry("editor.table.shade.red"),
                    entry("editor.table.shade.orange"),
                    entry("editor.table.shade.yellow"),
                    entry("editor.table.shade.green"),
                    entry("editor.table.shade.blue"),
                    entry("editor.table.shade.purple"),
                    Separator,
                    switch("editor.table.alignTop"),
                    switch("editor.table.alignMiddle"),
                    switch("editor.table.alignBottom"),
                    Separator,
                    switch("editor.table.textAcross"),
                    switch("editor.table.textUp"),
                    switch("editor.table.textDown"),
                ],
            ),
            Separator,
            entry("editor.table.caption"),
            entry("editor.table.formula"),
            entry("editor.table.sum"),
            submenu(
                "Sort and convert",
                &[
                    entry("editor.table.sortAscending"),
                    entry("editor.table.sortDescending"),
                    Separator,
                    entry("editor.table.splitTable"),
                    entry("editor.table.joinTables"),
                    Separator,
                    entry("editor.table.toText"),
                ],
            ),
        ],
    ),
    menu(
        "Tools",
        &[
            switch("editor.vim.toggle"),
            Part(
                When(HasVim),
                &[
                    switch("view.whichKey.toggle"),
                    switch("view.relativeLineNumbers.toggle"),
                    switch("view.vimDisplayLines.toggle"),
                    entry("app.vimMappings"),
                ],
            ),
            Separator,
            submenu(
                "Language",
                &[
                    entry("workspace.language"),
                    entry("editor.language.chapter"),
                    entry("editor.language.text"),
                ],
            ),
            switch("editor.markdownShortcuts.toggle"),
            submenu(
                "Spelling",
                &[
                    entry("editor.spelling.suggest"),
                    entry("editor.spelling.addToProject"),
                    entry("editor.spelling.addToPersonal"),
                    Separator,
                    entry("editor.spelling.list"),
                    entry("editor.spelling.words"),
                ],
            ),
        ],
    ),
    menu(
        "Help",
        &[
            entry("app.keyBindings"),
            entry("palette.commands"),
            Separator,
            entry("workspace.openSample"),
            entry("app.website"),
            Separator,
            entry("app.checkForUpdates").named("Update"),
            entry("app.about"),
        ],
    ),
];

pub const EDITOR_OPTIONS: Menu = Menu {
    title: "EDITOR",
    items: &[
        Part(
            When(HasVim),
            &[
                switch("editor.vim.toggle"),
                switch("view.whichKey.toggle"),
                switch("view.vimDisplayLines.toggle"),
            ],
        ),
        switch("view.lineNumbers.toggle"),
        switch("view.paragraphBars.toggle").while_on(&["view.lineNumbers.toggle"]),
        Part(
            When(HasVim),
            &[switch("view.relativeLineNumbers.toggle").while_on(&["view.lineNumbers.toggle"])],
        ),
    ],
    stays_open: true,
};

const TABLE_INSERT: &[MenuItem] = &[
    entry("editor.table.rowAbove").named("Row above"),
    entry("editor.table.rowBelow").named("Row below"),
    entry("editor.table.columnBefore").named("Column left"),
    entry("editor.table.columnAfter").named("Column right"),
];
const TABLE_CELLS: &[MenuItem] = &[
    entry("editor.table.merge"),
    entry("editor.table.split"),
    entry("editor.table.divide"),
];
const TABLE_DELETE: &[MenuItem] = &[
    entry("editor.table.deleteRow").named("Row"),
    entry("editor.table.deleteColumn").named("Column"),
    entry("editor.table.delete").named("Table"),
];

const TABLE: &[MenuItem] = &[
    submenu("Insert row or column", TABLE_INSERT),
    submenu("Delete", TABLE_DELETE),
    submenu("Merge and split", TABLE_CELLS),
    submenu(
        "Size",
        &[
            entry("editor.table.distributeColumns"),
            entry("editor.table.distributeRows"),
            entry("editor.table.resetSizes"),
            Separator,
            entry("editor.table.properties"),
        ],
    ),
    submenu(
        "Table in this cell",
        &[
            entry("editor.table.insertSized"),
            entry("editor.table.pasteNested"),
        ],
    ),
    entry("editor.table.caption"),
    entry("editor.table.formula"),
];

const NEW_OBJECTS: &[MenuItem] = &[
    entry("editor.image.insert"),
    entry("editor.image.insertInText"),
    entry("editor.table.insertSized"),
    entry("editor.table.fromText"),
];

const CHANGES: &[MenuItem] = &[submenu(
    "Changes",
    &[
        switch("editor.change.track"),
        switch("editor.change.show"),
        Separator,
        entry("editor.change.next"),
        entry("editor.change.previous"),
        Separator,
        entry("editor.change.accept"),
        entry("editor.change.reject"),
        entry("editor.change.acceptAll"),
        entry("editor.change.rejectAll"),
    ],
)];

const CHANGE_AT_CARET: &[MenuItem] = &[Part(
    When(OnChange),
    &[entry("editor.change.accept"), entry("editor.change.reject")],
)];

const COMMENTS: &[MenuItem] = &[submenu(
    "Comments",
    &[
        entry("editor.comment.add"),
        entry("editor.comment.next"),
        entry("editor.comment.previous"),
        entry("editor.comment.list"),
        Separator,
        entry("editor.comment.answer"),
        entry("editor.comment.change"),
        entry("editor.comment.resolve"),
        Part(When(HasRevisions), REVISION_FROM_COMMENT),
        entry("editor.comment.delete"),
    ],
)];

const SHOWN_COMMENTS: &[MenuItem] = &[
    switch("view.comments.toggle"),
    switch("view.resolvedComments.toggle").while_on(&["view.comments.toggle"]),
];

const REVISION_FROM_COMMENT: &[MenuItem] = &[entry("editor.comment.revise")];

const COMMENT_AT_CARET: &[MenuItem] = &[
    entry("editor.comment.add"),
    Part(
        When(OnComment),
        &[
            entry("editor.comment.answer"),
            entry("editor.comment.resolve"),
            Part(When(HasRevisions), REVISION_FROM_COMMENT),
            entry("editor.comment.delete"),
        ],
    ),
];

const REVISIONS: &[MenuItem] = &[
    entry("editor.revision.create"),
    entry("editor.revision.show"),
    entry("editor.revision.list"),
    entry("editor.version.save"),
    entry("editor.version.switch"),
];

const REVISIONS_IN_TAB: &[MenuItem] = &[
    entry("editor.revision.create"),
    entry("editor.revision.show"),
    entry("editor.version.save"),
    entry("editor.version.switch"),
];

pub const TEXT_MENU: Menu = menu(
    "",
    &[
        Part(
            When(OnUnknownWord),
            &[
                entry("editor.spelling.addToProject"),
                entry("editor.spelling.addToPersonal"),
            ],
        ),
        Separator,
        entry("editor.cut"),
        entry("editor.copy"),
        entry("editor.paste"),
        entry("editor.pasteOriginal"),
        entry("editor.pastePlain"),
        Separator,
        entry("editor.link.edit"),
        Part(
            When(OnLink),
            &[entry("editor.link.open"), entry("editor.link.remove")],
        ),
        Separator,
        Part(When(HasReview), COMMENT_AT_CARET),
        Part(When(HasReview), CHANGE_AT_CARET),
        Part(When(OnContents), CONTENTS),
        Part(When(HasRevisions), REVISIONS),
        Separator,
        Part(When(OnImage), IMAGE),
        Separator,
        Part(When(InTable), TABLE),
        Part(Unless(InTable), NEW_OBJECTS),
    ],
);

pub const CHAPTER_MENU: Menu = menu(
    "",
    &[
        entry("workspace.renameChapter"),
        entry("workspace.duplicateChapter"),
        entry("workspace.moveChapterUp"),
        entry("workspace.moveChapterDown"),
        entry("workspace.deleteChapter"),
    ],
);

pub const OUTLINE_MENU: Menu = menu(
    "",
    &[
        entry("editor.section.moveUp"),
        entry("editor.section.moveDown"),
    ],
);

const FOLLOW_THE_CURSOR: MenuItem = switch("view.panelFollowsCursor.toggle");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SettingsTab {
    Page,
    Text,
    Table,
    Image,
    Box,
    Contents,
    Comments,
    Revisions,
    Ttrpg,
    Tags,
    Extension(u32),
}

const PAGE_TAB: Menu = menu(
    "",
    &[
        entry("view.pageSetup.reset").named("Reset to defaults"),
        Separator,
        FOLLOW_THE_CURSOR,
    ],
);
const TEXT_TAB: Menu = menu(
    "",
    &[entry("editor.style.reset"), Separator, FOLLOW_THE_CURSOR],
);
const BOX_TAB: Menu = menu(
    "",
    &[entry("editor.callout.styles"), Separator, FOLLOW_THE_CURSOR],
);
const COMMENTS_TAB: Menu = menu(
    "",
    &[
        switch("view.comments.toggle"),
        switch("view.resolvedComments.toggle").while_on(&["view.comments.toggle"]),
        Separator,
        switch("editor.change.show"),
        entry("editor.change.acceptAll"),
        entry("editor.change.rejectAll"),
    ],
);
const REVISIONS_TAB: Menu = menu("", REVISIONS_IN_TAB);
const PLAIN_TAB: Menu = menu("", &[FOLLOW_THE_CURSOR]);

impl SettingsTab {
    pub const ALL: [Self; 10] = [
        Self::Page,
        Self::Text,
        Self::Table,
        Self::Image,
        Self::Box,
        Self::Contents,
        Self::Comments,
        Self::Revisions,
        Self::Ttrpg,
        Self::Tags,
    ];

    pub const fn is_list(self) -> bool {
        matches!(
            self,
            Self::Comments | Self::Revisions | Self::Ttrpg | Self::Tags | Self::Extension(_)
        )
    }

    pub const fn menu(self) -> Menu {
        match self {
            Self::Page => PAGE_TAB,
            Self::Text => TEXT_TAB,
            Self::Table
            | Self::Image
            | Self::Contents
            | Self::Ttrpg
            | Self::Tags
            | Self::Extension(_) => PLAIN_TAB,
            Self::Box => BOX_TAB,
            Self::Comments => COMMENTS_TAB,
            Self::Revisions => REVISIONS_TAB,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectEntry {
    RecentProjects,
    Entry(MenuEntry),
}

const fn project_entry(command: &'static str, own_label: Option<&'static str>) -> ProjectEntry {
    ProjectEntry::Entry(MenuEntry {
        command,
        own_label,
        is_switch: false,
        needs_switched_on: &[],
    })
}

pub const PROJECT_MENU: &[ProjectEntry] = &[
    ProjectEntry::RecentProjects,
    project_entry("workspace.createProject", None),
    project_entry("workspace.openProjectFile", None),
    project_entry("workspace.openFolder", Some("Open folder…")),
    project_entry("workspace.importProject", None),
    project_entry("workspace.importVault", None),
];
