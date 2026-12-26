//! Boxes that follow the text they show (SPEC-064 D7).
//!
//! The game's layout groups size a line's boxes by the text in them; the capture has the boxes of the text it was taken with ("Time: 00:00:20", "0u"). A live text
//! that fits its captured box leaves everything where the capture has it. One that does not makes its box as wide as it is:
//!
//! - the HUD's time panel (first of a row that hangs from the right edge) grows to the left;
//! - a line of the Load card keeps its two ends: the room comes from the line's flexible label, and a line with no room left takes a smaller font (the game's
//!   auto-sized texts do).

use super::Node;
use super::compose::FrameContext;
use super::menu_panels::menu_live_text;
use crate::ui::FontRole;

/// What a node's box differs from the captured one by, in canvas units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LiveBox {
    /// How far its left edge moves.
    pub(super) dx: f32,
    /// How much wider it is.
    pub(super) dw: f32,
    /// What its font size is multiplied by.
    pub(super) font: f32,
}

/// A text may be this much wider than its box and still fit: our measure and the game's differ by less (the captured time panel's text is 106.16 wide in
/// the game and 107.13 here).
const SLACK: f32 = 1.5;
/// The smallest font a line is shrunk to, against the captured one (10 for the card's 25: the game's auto-sizing stops there).
const MIN_FONT: f32 = 0.4;

/// One box of a line: where the layout has it, what its text needs and whether it takes the room the others leave.
#[derive(Clone, Copy, Debug)]
struct Cell {
    x0: f32,
    x1: f32,
    /// The width its text needs (margins included), `None` for a picture.
    need: Option<f32>,
    /// The part of `need` that is margins, which no font size changes.
    margins: f32,
    flexible: bool,
    /// The space between it and the box before it.
    gap: f32,
}

/// The boxes of a line from `cells[0].x0` to `right`, and what the font sizes are multiplied by. `None` when every text fits the box it has.
fn solve_line(cells: &[Cell], right: f32) -> Option<(Vec<[f32; 2]>, f32)> {
    let left = cells.first()?.x0;
    let fits = cells.iter().all(|cell| {
        cell.need
            .is_none_or(|need| need <= cell.x1 - cell.x0 + SLACK)
    }) && cells.last()?.x1 <= right + SLACK;
    if fits {
        return None;
    }
    let room = right - left - cells.iter().skip(1).map(|cell| cell.gap).sum::<f32>();
    let captured = |cell: &Cell| cell.x1 - cell.x0;
    // As captured or as wide as the text, whichever is more; when that is too much, only as wide as the text.
    let mut widths: Vec<f32> = cells
        .iter()
        .map(|cell| match cell.need {
            Some(need) if cell.flexible => need,
            Some(need) => need.max(captured(cell)),
            None => captured(cell),
        })
        .collect();
    if widths.iter().sum::<f32>() > room {
        for (width, cell) in widths.iter_mut().zip(cells) {
            *width = cell.need.unwrap_or(*width);
        }
    }
    let total: f32 = widths.iter().sum();
    let mut font = 1.0;
    if total > room {
        let fixed: f32 = cells
            .iter()
            .map(|cell| {
                if cell.need.is_some() {
                    cell.margins
                } else {
                    captured(cell)
                }
            })
            .sum();
        font = ((room - fixed) / (total - fixed)).max(MIN_FONT);
        for (width, cell) in widths.iter_mut().zip(cells) {
            if cell.need.is_some() {
                *width = (*width - cell.margins) * font + cell.margins;
            }
        }
    } else if let Some(index) = cells.iter().position(|cell| cell.flexible) {
        widths[index] += room - total;
    }
    let mut x = left;
    let boxes = widths
        .iter()
        .zip(cells)
        .enumerate()
        .map(|(index, (width, cell))| {
            if index > 0 {
                x += cell.gap;
            }
            let from = x;
            x += width;
            [from, x]
        })
        .collect();
    Some((boxes, font))
}

/// The horizontal extent of `node` in this canvas.
fn extent(context: &FrameContext<'_>, node: &Node) -> Option<[f32; 2]> {
    context
        .relaid
        .and_then(|relaid| relaid.rect_of(node))
        .or(node.native_rect)
        // (A label with less room than none has no width: that is how it is drawn.)
        .map(|[x0, _, x1, _]| [x0, x1.max(x0)])
}

/// The width of the widest line of `content` in the font of `node`'s text, with the text's margins.
fn text_width(context: &FrameContext<'_>, node: &Node, content: &str) -> Option<f32> {
    let text = node.texts.first()?;
    let px = text.font_size;
    let bold = format!("{} {}", text.font_style, text.text_style)
        .to_ascii_lowercase()
        .contains("bold");
    let name = text.font.as_ref().map(|font| {
        if bold {
            format!("{}{}", font.name, crate::text_sdf::BOLD_SUFFIX)
        } else {
            font.name.clone()
        }
    });
    let widest = content
        .lines()
        .map(|line| {
            context
                .metrics
                .map_or(line.chars().count() as f32 * px * 0.52, |metrics| {
                    metrics.measure_named(name.as_deref(), FontRole::Bold, line, px)
                })
        })
        .fold(0.0, f32::max);
    Some(widest + margins(node))
}

/// The margins left and right of `node`'s text.
fn margins(node: &Node) -> f32 {
    node.texts
        .first()
        .and_then(|text| text.margin)
        .map_or(0.0, |margin| margin.x + margin.z)
}

/// The leaves of a line that the layout places: its texts and its pictures, left to right, each with whether its box takes the room left.
fn leaves<'n>(node: &'n Node, out: &mut Vec<&'n Node>) {
    for child in &node.children {
        if child.native_rect.is_none() || !child.active_in_hierarchy {
            continue;
        }
        if child.texts.is_empty() && child.images.is_empty() {
            leaves(child, out);
        } else {
            out.push(child);
        }
    }
}

/// Fills `context.live_boxes` for what hangs from `node`, when it is a panel whose boxes follow their text.
pub(super) fn follow_texts(context: &mut FrameContext<'_>, node: &Node) {
    if node.path.ends_with("/TopRight/timePanel") {
        time_panel(context, node);
    } else if node
        .path
        .ends_with("/LoadGamePanel/SelectedPanel/SaveInfo/List")
    {
        for line in &node.children {
            card_line(context, line);
        }
    }
}

fn key(node: &Node) -> usize {
    std::ptr::from_ref(node) as usize
}

/// What `node`'s box differs from the captured one by, if it does.
pub(super) fn of(context: &FrameContext<'_>, node: &Node) -> Option<LiveBox> {
    context.live_boxes.get(&key(node)).copied()
}

fn time_panel(context: &mut FrameContext<'_>, panel: &Node) {
    let (Some(app), Some(label)) = (context.app, panel.children.first()) else {
        return;
    };
    let Some(text) = label.texts.first() else {
        return;
    };
    let content = super::compose::live_text(app, label, text, &mut None);
    let (Some(need), Some([x0, x1])) =
        (text_width(context, label, &content), extent(context, label))
    else {
        return;
    };
    let grown = need - (x1 - x0);
    if grown > SLACK {
        let live = LiveBox {
            dx: -grown,
            dw: grown,
            font: 1.0,
        };
        context.live_boxes.insert(key(panel), live);
        context.live_boxes.insert(key(label), live);
    }
}

fn card_line(context: &mut FrameContext<'_>, line: &Node) {
    let (Some(menu), Some([_, right])) = (context.menu, extent(context, line)) else {
        return;
    };
    let mut nodes = Vec::new();
    leaves(line, &mut nodes);
    let mut cells = Vec::with_capacity(nodes.len());
    let mut before: Option<&Node> = None;
    for &node in &nodes {
        let Some([x0, x1]) = extent(context, node) else {
            return;
        };
        // The groups' spacing is the capture's in any canvas.
        let gap = before
            .and_then(|before| Some(node.native_rect?[0] - before.native_rect?[2]))
            .map_or(0.0, |gap| gap.max(0.0));
        before = Some(node);
        let need = node
            .texts
            .first()
            .and_then(|text| text_width(context, node, &menu_live_text(menu, node, &text.text)));
        let flexible = node
            .layout
            .element
            .is_some_and(|element| element.flexible[0] > 0.0);
        cells.push(Cell {
            x0,
            x1,
            need,
            margins: margins(node),
            flexible,
            gap,
        });
    }
    let Some((boxes, font)) = solve_line(&cells, right) else {
        return;
    };
    for ((node, cell), [x0, x1]) in nodes.iter().zip(&cells).zip(boxes) {
        context.live_boxes.insert(
            key(node),
            LiveBox {
                dx: x0 - cell.x0,
                dw: (x1 - x0) - (cell.x1 - cell.x0),
                font,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{Cell, solve_line};

    fn cell(x0: f32, x1: f32, need: f32, flexible: bool) -> Cell {
        Cell {
            x0,
            x1,
            need: Some(need),
            margins: 0.0,
            flexible,
            gap: 0.0,
        }
    }

    #[test]
    fn a_line_whose_texts_fit_stays_as_captured() {
        assert!(
            solve_line(
                &[cell(0.0, 60.0, 50.0, true), cell(60.0, 100.0, 40.4, false)],
                100.0
            )
            .is_none()
        );
    }

    #[test]
    fn a_longer_value_takes_its_room_from_the_flexible_label_and_ends_at_the_same_edge() {
        let (boxes, font) = solve_line(
            &[cell(0.0, 60.0, 30.0, true), cell(60.0, 100.0, 55.0, false)],
            100.0,
        )
        .expect("the value does not fit");
        assert_eq!(boxes, [[0.0, 45.0], [45.0, 100.0]]);
        assert!((font - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_line_with_no_room_left_takes_a_smaller_font_and_overlaps_nothing() {
        let (boxes, font) = solve_line(
            &[cell(0.0, 60.0, 80.0, true), cell(60.0, 100.0, 120.0, false)],
            100.0,
        )
        .expect("the texts do not fit");
        assert!((font - 0.5).abs() < 1e-6);
        assert_eq!(boxes, [[0.0, 40.0], [40.0, 100.0]]);
        // A margin is as wide in any font.
        let value = Cell {
            margins: 20.0,
            ..cell(60.0, 100.0, 120.0, false)
        };
        let (boxes, font) =
            solve_line(&[cell(0.0, 60.0, 60.0, true), value], 100.0).expect("no room");
        assert!((font - 0.5).abs() < 1e-6);
        assert_eq!(boxes, [[0.0, 30.0], [30.0, 100.0]]);
    }
}
