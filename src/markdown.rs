use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Heading {
    pub level: HeadingLevel,
    pub text: String,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Paragraph {
    pub text: String,
    pub line: usize,
    pub section: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CodeBlock {
    pub content: String,
    pub line: usize,
    pub section: Option<String>,
    pub is_text_fence: bool,
    pub language: Option<String>,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpanKind {
    Text,
    InlineCode,
    Math,
    LinkTarget,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Span {
    pub text: String,
    pub line: usize,
    pub section: Option<String>,
    pub kind: SpanKind,
    // AST owner offsets distinguish logical blocks and cells on the same line.
    pub block: usize,
    pub table_row: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Table {
    pub line: usize,
    pub section: Option<String>,
    pub headers: Vec<TableCell>,
    pub rows: Vec<TableRow>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TableCell {
    pub text: String,
    pub block: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TableRow {
    pub line: usize,
    pub cells: Vec<TableCell>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MarkdownDocument {
    pub first_block_is_h1: bool,
    pub headings: Vec<Heading>,
    pub paragraphs: Vec<Paragraph>,
    pub code_blocks: Vec<CodeBlock>,
    pub spans: Vec<Span>,
    pub tables: Vec<Table>,
    pub raw_html_lines: Vec<usize>,
    pub raw: String,
}

#[derive(Debug)]
struct TextBlock {
    text: String,
    line: usize,
    section: Option<String>,
}

#[derive(Debug)]
struct CodeBuilder {
    block: TextBlock,
    is_text_fence: bool,
    language: Option<String>,
    range: Range<usize>,
}

pub(crate) fn parse_markdown(content: &str) -> MarkdownDocument {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_MATH);

    let mut document = MarkdownDocument {
        first_block_is_h1: false,
        headings: Vec::new(),
        paragraphs: Vec::new(),
        code_blocks: Vec::new(),
        spans: Vec::new(),
        tables: Vec::new(),
        raw_html_lines: Vec::new(),
        raw: content.to_owned(),
    };
    let mut depth = 0_usize;
    let mut saw_first_block = false;
    let mut current_section = None;
    let mut heading: Option<(HeadingLevel, TextBlock, usize)> = None;
    let mut paragraph: Option<TextBlock> = None;
    let mut code_block: Option<CodeBuilder> = None;
    let mut visible_blocks = Vec::new();
    let mut table_row = None;
    let mut current_table = None;
    let mut row: Option<(bool, TableRow)> = None;
    let mut cell: Option<TableCell> = None;

    for (event, range) in Parser::new_ext(content, options).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if depth == 0 && !saw_first_block {
                    document.first_block_is_h1 = matches!(
                        tag,
                        Tag::Heading {
                            level: HeadingLevel::H1,
                            ..
                        }
                    );
                    saw_first_block = true;
                }
                if matches!(
                    tag,
                    Tag::Heading { .. } | Tag::Paragraph | Tag::TableCell | Tag::Item
                ) {
                    visible_blocks.push(range.start);
                }
                if matches!(tag, Tag::TableHead | Tag::TableRow) {
                    table_row = Some(range.start);
                    row = Some((
                        matches!(tag, Tag::TableHead),
                        TableRow {
                            line: line_number(content, range.start),
                            cells: Vec::new(),
                        },
                    ));
                }
                if matches!(tag, Tag::TableCell) {
                    cell = Some(TableCell {
                        text: String::new(),
                        block: range.start,
                    });
                }
                match tag {
                    Tag::Heading { level, .. } if depth == 0 => {
                        heading = Some((
                            level,
                            TextBlock {
                                text: String::new(),
                                line: line_number(content, range.start),
                                section: None,
                            },
                            document.spans.len(),
                        ));
                    }
                    Tag::Heading { .. } => {}
                    Tag::Link { dest_url, .. } => document.spans.push(Span {
                        text: dest_url.into_string(),
                        line: line_number(content, range.start),
                        section: current_section.clone(),
                        kind: SpanKind::LinkTarget,
                        block: visible_blocks.last().copied().unwrap_or(range.start),
                        table_row,
                    }),
                    Tag::Paragraph => {
                        paragraph = Some(TextBlock {
                            text: String::new(),
                            line: line_number(content, range.start),
                            section: current_section.clone(),
                        });
                    }
                    Tag::CodeBlock(kind) => {
                        let language = match &kind {
                            CodeBlockKind::Fenced(info) => {
                                info.split_whitespace().next().map(str::to_ascii_lowercase)
                            }
                            CodeBlockKind::Indented => None,
                        };
                        code_block = Some(CodeBuilder {
                            is_text_fence: matches!(kind, CodeBlockKind::Fenced(info) if info.trim() == "text"),
                            language,
                            range: range.clone(),
                            block: TextBlock {
                                text: String::new(),
                                line: line_number(content, range.start),
                                section: current_section.clone(),
                            },
                        });
                    }
                    Tag::Table(_) => {
                        current_table = Some(document.tables.len());
                        document.tables.push(Table {
                            line: line_number(content, range.start),
                            section: current_section.clone(),
                            headers: Vec::new(),
                            rows: Vec::new(),
                        });
                    }
                    _ => {}
                }
                depth += 1;
            }
            Event::End(tag) => {
                depth = depth.saturating_sub(1);
                match tag {
                    TagEnd::Heading(level) => {
                        if let Some((_, block, first_span)) = heading.take() {
                            let text = block.text.trim().to_owned();
                            if level == HeadingLevel::H2 {
                                current_section = Some(text.clone());
                                for span in &mut document.spans[first_span..] {
                                    span.section = current_section.clone();
                                }
                            }
                            document.headings.push(Heading {
                                level,
                                text,
                                line: block.line,
                            });
                        }
                    }
                    TagEnd::Paragraph => {
                        if let Some(mut block) = paragraph.take() {
                            block.text = block.text.trim().to_owned();
                            document.paragraphs.push(Paragraph {
                                text: block.text,
                                line: block.line,
                                section: block.section,
                            });
                        }
                    }
                    TagEnd::CodeBlock => {
                        if let Some(builder) = code_block.take() {
                            document.code_blocks.push(CodeBlock {
                                content: builder.block.text,
                                line: builder.block.line,
                                section: builder.block.section,
                                is_text_fence: builder.is_text_fence,
                                language: builder.language,
                                range: builder.range.start..range.end,
                            });
                        }
                    }
                    TagEnd::TableCell => {
                        if let (Some(cell), Some((_, row))) = (cell.take(), &mut row) {
                            row.cells.push(cell);
                        }
                    }
                    TagEnd::TableHead | TagEnd::TableRow => {
                        if let (Some((head, row)), Some(table)) = (row.take(), current_table) {
                            if head {
                                document.tables[table].headers = row.cells;
                            } else {
                                document.tables[table].rows.push(row);
                            }
                        }
                    }
                    TagEnd::Table => current_table = None,
                    _ => {}
                }
                if matches!(
                    tag,
                    TagEnd::Heading(_) | TagEnd::Paragraph | TagEnd::TableCell | TagEnd::Item
                ) {
                    visible_blocks.pop();
                }
                if matches!(tag, TagEnd::TableHead | TagEnd::TableRow) {
                    table_row = None;
                }
            }
            Event::Text(text) | Event::FootnoteReference(text) => {
                if let Some(cell) = &mut cell {
                    cell.text.push_str(&text);
                }
                if code_block.is_none() {
                    document.spans.push(Span {
                        text: text.to_string(),
                        line: line_number(content, range.start),
                        section: current_section.clone(),
                        kind: SpanKind::Text,
                        block: visible_blocks.last().copied().unwrap_or(range.start),
                        table_row,
                    });
                }
                append_text(&mut heading, &mut paragraph, &mut code_block, &text);
            }
            Event::Code(text) => {
                if let Some(cell) = &mut cell {
                    cell.text.push_str(&text);
                }
                document.spans.push(Span {
                    text: text.to_string(),
                    line: line_number(content, range.start),
                    section: current_section.clone(),
                    kind: SpanKind::InlineCode,
                    block: visible_blocks.last().copied().unwrap_or(range.start),
                    table_row,
                });
                append_text(&mut heading, &mut paragraph, &mut code_block, &text);
            }
            Event::InlineMath(text) | Event::DisplayMath(text) => {
                if let Some(cell) = &mut cell {
                    cell.text.push_str(&text);
                }
                document.spans.push(Span {
                    text: text.to_string(),
                    line: line_number(content, range.start),
                    section: current_section.clone(),
                    kind: SpanKind::Math,
                    block: visible_blocks.last().copied().unwrap_or(range.start),
                    table_row,
                });
                append_text(&mut heading, &mut paragraph, &mut code_block, &text);
            }
            Event::SoftBreak | Event::HardBreak => {
                if let Some(cell) = &mut cell {
                    cell.text.push(' ');
                }
                if code_block.is_none() {
                    document.spans.push(Span {
                        text: " ".to_owned(),
                        line: line_number(content, range.start),
                        section: current_section.clone(),
                        kind: SpanKind::Text,
                        block: visible_blocks.last().copied().unwrap_or(range.start),
                        table_row,
                    });
                }
                append_text(&mut heading, &mut paragraph, &mut code_block, " ");
            }
            Event::Html(_) | Event::InlineHtml(_) => {
                document
                    .raw_html_lines
                    .push(line_number(content, range.start));
            }
            Event::Rule | Event::TaskListMarker(_) => {}
        }
    }
    document
}

fn append_text(
    heading: &mut Option<(HeadingLevel, TextBlock, usize)>,
    paragraph: &mut Option<TextBlock>,
    code_block: &mut Option<CodeBuilder>,
    text: &str,
) {
    if let Some(builder) = code_block {
        builder.block.text.push_str(text);
    } else if let Some((_, block, _)) = heading {
        block.text.push_str(text);
    } else if let Some(block) = paragraph {
        block.text.push_str(text);
    }
}

fn line_number(content: &str, offset: usize) -> usize {
    content
        .get(Range {
            start: 0,
            end: offset,
        })
        .unwrap_or_default()
        .bytes()
        .filter(|byte| *byte == b'\n')
        .count()
        + 1
}
