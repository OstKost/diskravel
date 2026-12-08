//! Character-cell treemap.
//!
//! Areas are proportional to item sizes. The layout recursively splits the
//! rectangle along its longer side at the weighted median, which keeps tiles
//! reasonably balanced without depending on a GUI toolkit. Output uses Unicode
//! box drawing by default and falls back to pure ASCII for limited terminals.

use crate::model::human_bytes;

/// One tile of a character treemap.
#[derive(Clone, Copy, Debug)]
pub struct TreemapItem<'a> {
    pub label: &'a str,
    pub size: u64,
}

impl<'a> TreemapItem<'a> {
    pub const fn new(label: &'a str, size: u64) -> Self {
        Self { label, size }
    }
}

#[derive(Clone, Copy, Debug)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[derive(Clone, Copy, Debug)]
struct Tile {
    item: usize,
    rect: Rect,
}

/// Renders `items` into a `width` × `height` character grid.
pub fn render(items: &[TreemapItem<'_>], width: usize, height: usize, unicode: bool) -> String {
    if width == 0 || height == 0 {
        return String::new();
    }

    let indices: Vec<usize> = (0..items.len())
        .filter(|&index| items[index].size > 0)
        .collect();
    let mut tiles = Vec::new();
    if !indices.is_empty() {
        split(
            items,
            &indices,
            Rect {
                x: 0.0,
                y: 0.0,
                w: width as f64,
                h: height as f64,
            },
            &mut tiles,
        );
    }

    let mut grid = Grid::new(width, height);
    let chars = if unicode {
        BoxChars::UNICODE
    } else {
        BoxChars::ASCII
    };
    for tile in &tiles {
        let item = &items[tile.item];
        draw_tile(&mut grid, tile.rect, item, chars);
    }

    grid.into_string()
}

fn split(items: &[TreemapItem<'_>], indices: &[usize], rect: Rect, tiles: &mut Vec<Tile>) {
    if indices.is_empty() || rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    if indices.len() == 1 {
        tiles.push(Tile {
            item: indices[0],
            rect,
        });
        return;
    }

    let total: u128 = indices.iter().map(|&index| items[index].size as u128).sum();
    if total == 0 {
        return;
    }

    // Split at the item that brings the left group closest to half the size.
    let mut accumulated = 0u128;
    let mut split_at = 1;
    for (position, &index) in indices.iter().enumerate().take(indices.len() - 1) {
        accumulated += items[index].size as u128;
        split_at = position + 1;
        if accumulated * 2 >= total {
            break;
        }
    }
    let left_total: u128 = indices[..split_at]
        .iter()
        .map(|&index| items[index].size as u128)
        .sum();
    let ratio = (left_total as f64 / total as f64).clamp(0.0, 1.0);

    if rect.w >= rect.h {
        let left_width = (rect.w * ratio).clamp(0.0, rect.w);
        split(
            items,
            &indices[..split_at],
            Rect {
                w: left_width,
                ..rect
            },
            tiles,
        );
        split(
            items,
            &indices[split_at..],
            Rect {
                x: rect.x + left_width,
                w: rect.w - left_width,
                ..rect
            },
            tiles,
        );
    } else {
        let top_height = (rect.h * ratio).clamp(0.0, rect.h);
        split(
            items,
            &indices[..split_at],
            Rect {
                h: top_height,
                ..rect
            },
            tiles,
        );
        split(
            items,
            &indices[split_at..],
            Rect {
                y: rect.y + top_height,
                h: rect.h - top_height,
                ..rect
            },
            tiles,
        );
    }
}

#[derive(Clone, Copy)]
struct BoxChars {
    horizontal: char,
    vertical: char,
    top_left: char,
    top_right: char,
    bottom_left: char,
    bottom_right: char,
    cross: char,
    tee_down: char,
    tee_up: char,
    tee_left: char,
    tee_right: char,
    fallback: char,
}

impl BoxChars {
    const ASCII: Self = Self {
        horizontal: '-',
        vertical: '|',
        top_left: '+',
        top_right: '+',
        bottom_left: '+',
        bottom_right: '+',
        cross: '+',
        tee_down: '+',
        tee_up: '+',
        tee_left: '+',
        tee_right: '+',
        fallback: '#',
    };

    const UNICODE: Self = Self {
        horizontal: '─',
        vertical: '│',
        top_left: '┌',
        top_right: '┐',
        bottom_left: '└',
        bottom_right: '┘',
        cross: '┼',
        tee_down: '┬',
        tee_up: '┴',
        tee_left: '┤',
        tee_right: '├',
        fallback: '▓',
    };
}

fn draw_tile(grid: &mut Grid, rect: Rect, item: &TreemapItem<'_>, chars: BoxChars) {
    let x0 = rect.x.floor() as isize;
    let y0 = rect.y.floor() as isize;
    let x1 = (rect.x + rect.w).ceil() as isize - 1;
    let y1 = (rect.y + rect.h).ceil() as isize - 1;

    if x1 <= x0 || y1 <= y0 {
        grid.put(x0, y0, chars.fallback);
        return;
    }

    for x in x0..=x1 {
        grid.put(x, y0, chars.horizontal);
        grid.put(x, y1, chars.horizontal);
    }
    for y in y0..=y1 {
        grid.put(x0, y, chars.vertical);
        grid.put(x1, y, chars.vertical);
    }
    let at_left = x0 <= 0;
    let at_right = x1 as usize >= grid.width - 1;
    let at_top = y0 <= 0;
    let at_bottom = y1 as usize >= grid.height - 1;

    // Corners are junctions when a tile touches another tile, so shared
    // borders form one continuous grid instead of overlapping rectangles.
    let top_left = match (at_top, at_left) {
        (true, true) => chars.top_left,
        (true, false) => chars.tee_down,
        (false, true) => chars.tee_right,
        (false, false) => chars.cross,
    };
    let top_right = match (at_top, at_right) {
        (true, true) => chars.top_right,
        (true, false) => chars.tee_down,
        (false, true) => chars.tee_left,
        (false, false) => chars.cross,
    };
    let bottom_left = match (at_bottom, at_left) {
        (true, true) => chars.bottom_left,
        (true, false) => chars.tee_up,
        (false, true) => chars.tee_right,
        (false, false) => chars.cross,
    };
    let bottom_right = match (at_bottom, at_right) {
        (true, true) => chars.bottom_right,
        (true, false) => chars.tee_up,
        (false, true) => chars.tee_left,
        (false, false) => chars.cross,
    };
    grid.put(x0, y0, top_left);
    grid.put(x1, y0, top_right);
    grid.put(x0, y1, bottom_left);
    grid.put(x1, y1, bottom_right);

    let inner_width = (x1 - x0 - 1).max(0) as usize;
    if inner_width < 3 || y1 - y0 < 2 {
        return;
    }
    let label: String = item.label.chars().take(inner_width).collect();
    grid.write_text(x0 + 1, y0 + 1, &label);

    let size_line = human_bytes(item.size);
    if y1 - y0 >= 3 && size_line.chars().count() <= inner_width {
        grid.write_text(x0 + 1, y0 + 2, &size_line);
    }
}

struct Grid {
    chars: Vec<Vec<char>>,
    width: usize,
    height: usize,
}

impl Grid {
    fn new(width: usize, height: usize) -> Self {
        Self {
            chars: vec![vec![' '; width]; height],
            width,
            height,
        }
    }

    fn put(&mut self, x: isize, y: isize, ch: char) {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return;
        }
        self.chars[y as usize][x as usize] = ch;
    }

    fn write_text(&mut self, x: isize, y: isize, text: &str) {
        if y < 0 || y as usize >= self.height {
            return;
        }
        for (offset, ch) in text.chars().enumerate() {
            self.put(x + offset as isize, y, ch);
        }
    }

    fn into_string(self) -> String {
        self.chars
            .into_iter()
            .map(|row| row.into_iter().collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items() -> Vec<TreemapItem<'static>> {
        vec![
            TreemapItem::new("media", 50),
            TreemapItem::new("src", 30),
            TreemapItem::new("tmp", 20),
        ]
    }

    #[test]
    fn renders_requested_dimensions() {
        let output = render(&items(), 60, 15, false);
        assert_eq!(output.lines().count(), 15);
        assert!(output.lines().all(|line| line.chars().count() <= 60));
    }

    #[test]
    fn labels_are_visible_in_large_tiles() {
        let output = render(&items(), 80, 24, false);
        assert!(output.contains("media"));
        assert!(output.contains("src"));
        // `tmp` is the smallest tile and may be too narrow for a label.
    }

    #[test]
    fn unicode_and_ascii_both_render() {
        let ascii = render(&items(), 40, 10, false);
        let unicode = render(&items(), 40, 10, true);
        assert!(ascii.contains('+'));
        assert!(unicode.contains('┌') || unicode.contains('│'));
    }

    #[test]
    fn empty_and_zero_sizes_do_not_panic() {
        assert_eq!(render(&[], 10, 5, false).lines().count(), 5);
        let zero = [TreemapItem::new("zero", 0)];
        assert_eq!(render(&zero, 10, 5, false).lines().count(), 5);
        assert!(render(&items(), 0, 5, false).is_empty());
    }

    #[test]
    fn area_is_proportional_to_size() {
        let items = items();
        let indices: Vec<usize> = (0..items.len()).collect();
        let mut tiles = Vec::new();
        split(
            &items,
            &indices,
            Rect {
                x: 0.0,
                y: 0.0,
                w: 60.0,
                h: 20.0,
            },
            &mut tiles,
        );
        let area = |item: usize| {
            tiles
                .iter()
                .filter(|tile| tile.item == item)
                .map(|tile| tile.rect.w * tile.rect.h)
                .sum::<f64>()
        };
        let total = 60.0 * 20.0;
        assert!((area(0) / total - 0.5).abs() < 0.02);
        assert!((area(1) / total - 0.3).abs() < 0.02);
        assert!((area(2) / total - 0.2).abs() < 0.02);
    }
}
