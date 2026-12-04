//! Geometry of ASCII boxes and vertical connectors, independent of Markdown.

use unicode_width::UnicodeWidthStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueKind {
    Box,
    Connector,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Issue {
    /// Zero-based row in the supplied diagram.
    pub row: usize,
    pub kind: IssueKind,
    pub message: String,
}

#[derive(Debug, Default)]
pub struct Layout {
    pub issues: Vec<Issue>,
    /// Closed boxes with at least one nonempty content row.
    pub complete_boxes: usize,
}

pub fn inspect(lines: &[&str]) -> Layout {
    let mut layout = Layout::default();
    let mut open_boxes: Vec<OpenBox> = Vec::new();
    let mut previous_lanes: Option<Lanes> = None;
    let rows: Vec<_> = lines.iter().copied().map(Row::new).collect();
    for (index, (line, row)) in lines.iter().zip(&rows).enumerate() {
        let mut closed = Vec::new();
        open_boxes.retain_mut(|frame| {
            let span = frame.span;
            if row.borders.contains(&span) {
                layout.complete_boxes += usize::from(frame.labelled);
                closed.push(span);
                false
            } else if let Some(body) = row.body(line, span) {
                frame.labelled |= !body.trim().is_empty();
                true
            } else {
                layout.issues.push(Issue {
                    row: index,
                    kind: IssueKind::Box,
                    message: format!(
                        "ASCII box needs side bars or a closing border at display columns {} and {}",
                        span.0 + 1,
                        span.1 + 1,
                    ),
                });
                false
            }
        });

        if let Some(next) = rows.get(index + 1) {
            for &span in &row.borders {
                if closed.contains(&span) {
                    continue;
                }
                // A border run can also be a branch junction. Look for a body
                // with a side and content, or matching corners around a row.
                let side_and_content =
                    next.has_side(span) && (next.has_content || next.has_sides(span));
                let matching_bottom = !next.borders.contains(&span)
                    && rows
                        .get(index + 2)
                        .is_some_and(|bottom| bottom.borders.contains(&span));
                if side_and_content || matching_bottom {
                    open_boxes.push(OpenBox {
                        span,
                        row: index,
                        labelled: false,
                    });
                }
            }
        }

        let lanes = Lanes::new(line);
        if let Some(previous) = &previous_lanes {
            if lanes.drifted_from(previous) {
                layout.issues.push(Issue {
                    row: index,
                    kind: IssueKind::Connector,
                    message: format!(
                        "vertical graph connectors use display columns {:?}; previous row uses {:?}",
                        one_based(&lanes.columns),
                        one_based(&previous.columns),
                    ),
                });
            }
        }
        previous_lanes = Some(lanes);
    }

    for frame in open_boxes {
        layout.issues.push(Issue {
            row: frame.row,
            kind: IssueKind::Box,
            message: format!(
                "ASCII box has no closing border at display columns {} and {}",
                frame.span.0 + 1,
                frame.span.1 + 1,
            ),
        });
    }
    layout
}

pub fn is_structure_line(line: &str) -> bool {
    let text = line.trim();
    border_spans(line).next().is_some()
        || !Lanes::new(line).columns.is_empty()
        || text.contains(" -> ")
        || text.contains(" <- ")
        || (text.starts_with('[') && text.ends_with(']'))
        || probable_box_side(line)
}

type Span = (usize, usize);

struct OpenBox {
    span: Span,
    row: usize,
    labelled: bool,
}

struct Row {
    borders: Vec<Span>,
    pipes: Vec<(usize, usize)>,
    has_content: bool,
}

impl Row {
    fn new(line: &str) -> Self {
        Self {
            borders: border_spans(line).collect(),
            pipes: line
                .match_indices('|')
                .map(|(byte, _)| (column(line, byte), byte))
                .collect(),
            has_content: line
                .chars()
                .any(|c| !matches!(c, '|' | 'v' | '^') && !c.is_whitespace()),
        }
    }

    fn has_side(&self, (left, right): Span) -> bool {
        self.pipe_at(left).is_some() || self.pipe_at(right).is_some()
    }

    fn has_sides(&self, (left, right): Span) -> bool {
        self.pipe_at(left).is_some() && self.pipe_at(right).is_some()
    }

    fn body<'a>(&self, line: &'a str, (left, right): Span) -> Option<&'a str> {
        line.get(self.pipe_at(left)? + 1..self.pipe_at(right)?)
    }

    fn pipe_at(&self, column: usize) -> Option<usize> {
        let index = self
            .pipes
            .binary_search_by_key(&column, |&(col, _)| col)
            .ok()?;
        Some(self.pipes[index].1)
    }
}

fn border_spans(line: &str) -> impl Iterator<Item = Span> + '_ {
    let mut corners = line.match_indices('+').map(|(byte, _)| byte).peekable();
    std::iter::from_fn(move || {
        loop {
            let left = corners.next()?;
            let mut right = left;
            // Interior '+' junctions do not split a contiguous outer border.
            while let Some(&next) = corners.peek() {
                let middle = &line[right + 1..next];
                if middle.is_empty() || !middle.bytes().all(|b| b == b'-') {
                    break;
                }
                right = next;
                corners.next();
            }
            if right > left {
                let left_column = column(line, left);
                return Some((left_column, left_column + right - left));
            }
        }
    })
}

fn column(line: &str, byte: usize) -> usize {
    UnicodeWidthStr::width(&line[..byte])
}

fn one_based(columns: &[usize]) -> Vec<usize> {
    columns.iter().map(|column| column + 1).collect()
}

fn probable_box_side(line: &str) -> bool {
    let text = line.trim();
    text.starts_with('|')
        && text.ends_with('|')
        && text.chars().any(|c| c != '|' && !c.is_whitespace())
}

#[derive(Default)]
struct Lanes {
    columns: Vec<usize>,
    nodes: Vec<Span>,
    horizontal: bool,
}

impl Lanes {
    fn new(line: &str) -> Self {
        let mut lanes = Self::default();
        if probable_box_side(line) {
            return lanes;
        }
        let mut node_start = 0;
        let mut depth = 0;
        for (byte, character) in line.char_indices() {
            match character {
                '[' => {
                    if depth == 0 {
                        node_start = column(line, byte);
                    }
                    depth += 1;
                }
                ']' if depth > 0 => {
                    depth -= 1;
                    if depth == 0 {
                        lanes.nodes.push((node_start, column(line, byte) + 1));
                    }
                }
                _ if depth > 0 => {}
                '|' => lanes.columns.push(column(line, byte)),
                'v' | '^'
                    if (byte == 0 || line[..byte].ends_with(char::is_whitespace))
                        && (byte + 1 == line.len()
                            || line[byte + 1..].starts_with(char::is_whitespace)) =>
                {
                    lanes.columns.push(column(line, byte));
                }
                '-' | '+' | '<' | '>' => lanes.horizontal = true,
                _ if !character.is_whitespace() => return Self::default(),
                _ => {}
            }
        }
        lanes
    }

    fn drifted_from(&self, previous: &Self) -> bool {
        if self.horizontal
            || previous.horizontal
            || self.columns.is_empty()
            || previous.columns.is_empty()
        {
            return false;
        }
        // Nodes can start or end a lane; surviving lanes must stay straight.
        previous.columns.iter().any(|column| !self.accepts(*column))
            || self.columns.iter().any(|column| !previous.accepts(*column))
    }

    fn accepts(&self, column: usize) -> bool {
        self.columns.contains(&column)
            || self
                .nodes
                .iter()
                .any(|(start, end)| (*start..*end).contains(&column))
    }
}
