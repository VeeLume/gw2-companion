//! The arrangement: which widgets a dashboard shows, in what order and at what size, as
//! a plain value the app stores; and where each lands on the grid.

use crate::Breakpoint;

/// A widget's size on the dashboard's grid, in columns by rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum WidgetSize {
    /// One column, one row: a figure, a next step.
    #[default]
    Small,
    /// Two columns, one row: a chart over time.
    Wide,
    /// One column, two rows: a shelf of rows.
    Tall,
    /// Two columns, two rows.
    Large,
}

impl WidgetSize {
    pub const ALL: [WidgetSize; 4] = [
        WidgetSize::Small,
        WidgetSize::Wide,
        WidgetSize::Tall,
        WidgetSize::Large,
    ];

    /// Columns and rows it spans where the grid has the room.
    pub fn span(self) -> (u16, u16) {
        match self {
            WidgetSize::Small => (1, 1),
            WidgetSize::Wide => (2, 1),
            WidgetSize::Tall => (1, 2),
            WidgetSize::Large => (2, 2),
        }
    }

    /// The size's name in a widget's menu.
    pub fn label(self, texts: crate::l10n::Texts) -> String {
        match self {
            WidgetSize::Small => crate::l10n::kt!(texts, "kit-dashboard-size-small"),
            WidgetSize::Wide => crate::l10n::kt!(texts, "kit-dashboard-size-wide"),
            WidgetSize::Tall => crate::l10n::kt!(texts, "kit-dashboard-size-tall"),
            WidgetSize::Large => crate::l10n::kt!(texts, "kit-dashboard-size-large"),
        }
    }
}

/// How many columns the grid has at a breakpoint: four expanded, two medium, one
/// compact.
pub fn grid_columns(breakpoint: Breakpoint) -> u16 {
    match breakpoint {
        Breakpoint::Expanded => 4,
        Breakpoint::Medium => 2,
        Breakpoint::Compact => 1,
    }
}

/// One widget on the dashboard: the id the app declared it under, and its size.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Placed {
    pub id: String,
    pub size: WidgetSize,
}

impl Placed {
    pub fn new(id: impl Into<String>, size: WidgetSize) -> Placed {
        Placed {
            id: id.into(),
            size,
        }
    }
}

/// A widget taken off the dashboard, and where it was: what Undo puts back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removed {
    pub index: usize,
    pub placed: Placed,
}

/// A direction to move a widget in with the keyboard (Alt and an arrow).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Before the widget above it on the grid.
    Up,
    /// After the widget below it on the grid.
    Down,
    /// One earlier in the order.
    Left,
    /// One later in the order.
    Right,
}

/// Where a widget lands on the grid: its first column and row (from 0) and how many
/// of each it spans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridCell {
    pub column: u16,
    pub row: u16,
    pub columns: u16,
    pub rows: u16,
}

impl GridCell {
    fn overlaps_columns(&self, other: &GridCell) -> bool {
        self.column < other.column + other.columns && other.column < self.column + self.columns
    }

    fn column_distance(&self, other: &GridCell) -> u16 {
        self.column.abs_diff(other.column)
    }
}

/// Which widgets a dashboard shows, in order, each at its size: the value the app
/// stores (serializable with the kit's `serde` feature) and gives back. Widgets are
/// laid out in this order, left to right and top to bottom; the order is also the
/// keyboard's (Tab) and a screen reader's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Arrangement {
    widgets: Vec<Placed>,
}

impl Arrangement {
    /// The widgets in order; a repeated id keeps its first place.
    pub fn new(widgets: impl IntoIterator<Item = Placed>) -> Arrangement {
        let mut arrangement = Arrangement::default();
        for placed in widgets {
            arrangement.add(placed.id, placed.size);
        }
        arrangement
    }

    pub fn widgets(&self) -> &[Placed] {
        &self.widgets
    }

    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.widgets.iter().map(|p| p.id.as_str())
    }

    pub fn len(&self) -> usize {
        self.widgets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.widgets.is_empty()
    }

    pub fn contains(&self, id: &str) -> bool {
        self.index_of(id).is_some()
    }

    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.widgets.iter().position(|p| p.id == id)
    }

    pub fn size_of(&self, id: &str) -> Option<WidgetSize> {
        self.widgets.iter().find(|p| p.id == id).map(|p| p.size)
    }

    /// Add a widget at the end; `false` if it is already shown.
    pub fn add(&mut self, id: impl Into<String>, size: WidgetSize) -> bool {
        let id = id.into();
        if self.contains(&id) {
            return false;
        }
        self.widgets.push(Placed { id, size });
        true
    }

    /// Take a widget off; what [`Arrangement::restore`] puts back.
    pub fn remove(&mut self, id: &str) -> Option<Removed> {
        let index = self.index_of(id)?;
        let placed = self.widgets.remove(index);
        Some(Removed { index, placed })
    }

    /// Put a removed widget back where it was (or at the end, if the dashboard has
    /// fewer widgets now); `false` if it is shown again already.
    pub fn restore(&mut self, removed: Removed) -> bool {
        if self.contains(&removed.placed.id) {
            return false;
        }
        let index = removed.index.min(self.widgets.len());
        self.widgets.insert(index, removed.placed);
        true
    }

    /// Move a widget to `index` in the order (taken as after it left its place, so
    /// moving it onto a later widget puts it after that one); `false` if nothing moved.
    pub fn move_to(&mut self, id: &str, index: usize) -> bool {
        let Some(from) = self.index_of(id) else {
            return false;
        };
        let to = index.min(self.widgets.len() - 1);
        if from == to {
            return false;
        }
        let placed = self.widgets.remove(from);
        self.widgets.insert(to, placed);
        true
    }

    /// Move a widget `delta` places in the order (negative is earlier), stopping at
    /// either end; `false` if nothing moved.
    pub fn move_by(&mut self, id: &str, delta: isize) -> bool {
        let Some(from) = self.index_of(id) else {
            return false;
        };
        let to = from
            .saturating_add_signed(delta)
            .min(self.widgets.len() - 1);
        self.move_to(id, to)
    }

    /// Move a widget the way an arrow points on a grid of `columns`: Left and Right
    /// one place in the order; Up before the nearest widget above it (sharing a column),
    /// Down after the nearest one below it. `false` if nothing moved.
    pub fn move_toward(&mut self, id: &str, direction: Direction, columns: u16) -> bool {
        match direction {
            Direction::Left => self.move_by(id, -1),
            Direction::Right => self.move_by(id, 1),
            Direction::Up | Direction::Down => {
                let Some(from) = self.index_of(id) else {
                    return false;
                };
                let cells = self.place(columns);
                let here = cells[from];
                let target = cells
                    .iter()
                    .enumerate()
                    .filter(|(i, cell)| {
                        *i != from
                            && cell.overlaps_columns(&here)
                            && match direction {
                                Direction::Up => cell.row + cell.rows <= here.row,
                                _ => cell.row >= here.row + here.rows,
                            }
                    })
                    .min_by_key(|(_, cell)| {
                        // The nearest row first, then the nearest column.
                        let rows = match direction {
                            Direction::Up => here.row - (cell.row + cell.rows),
                            _ => cell.row - (here.row + here.rows),
                        };
                        (rows, cell.column_distance(&here))
                    })
                    .map(|(i, _)| i);
                target.is_some_and(|to| self.move_to(id, to))
            }
        }
    }

    /// Change a widget's size; `false` if it is not shown or has that size.
    pub fn resize(&mut self, id: &str, size: WidgetSize) -> bool {
        match self.widgets.iter_mut().find(|p| p.id == id) {
            Some(placed) if placed.size != size => {
                placed.size = size;
                true
            }
            _ => false,
        }
    }

    /// Keep only the widgets `known` knows, each at a size it allows: `known` gives a
    /// widget's allowed sizes and its default (a stored size no longer allowed becomes
    /// the default). For an arrangement loaded from an older version of the app.
    pub fn retain_known(&mut self, known: impl Fn(&str) -> Option<(Vec<WidgetSize>, WidgetSize)>) {
        let mut kept = Arrangement::default();
        for placed in std::mem::take(&mut self.widgets) {
            let Some((sizes, default)) = known(&placed.id) else {
                continue;
            };
            let size = if sizes.contains(&placed.size) {
                placed.size
            } else {
                default
            };
            kept.add(placed.id, size);
        }
        *self = kept;
    }

    /// Where each widget lands on a grid of `columns`, in order: each goes to the
    /// first place after the one before it where it fits (as CSS grid places items,
    /// without back-filling, so the order on screen is the order). A widget wider than
    /// the grid takes all its columns.
    pub fn place(&self, columns: u16) -> Vec<GridCell> {
        let columns = columns.max(1);
        let mut taken: Vec<Vec<bool>> = Vec::new();
        let free = |taken: &Vec<Vec<bool>>, row: u16, col: u16| {
            taken.get(row as usize).is_none_or(|r| !r[col as usize])
        };
        let (mut row, mut col) = (0u16, 0u16);
        let mut cells = Vec::with_capacity(self.widgets.len());
        for placed in &self.widgets {
            let (w, h) = placed.size.span();
            let w = w.min(columns);
            loop {
                if col + w > columns {
                    col = 0;
                    row += 1;
                    continue;
                }
                let fits = (row..row + h).all(|r| (col..col + w).all(|c| free(&taken, r, c)));
                if fits {
                    break;
                }
                col += 1;
            }
            while taken.len() < (row + h) as usize {
                taken.push(vec![false; columns as usize]);
            }
            for r in row..row + h {
                for c in col..col + w {
                    taken[r as usize][c as usize] = true;
                }
            }
            cells.push(GridCell {
                column: col,
                row,
                columns: w,
                rows: h,
            });
            col += w;
        }
        cells
    }

    /// How many rows the grid needs for `cells`.
    pub fn rows(cells: &[GridCell]) -> u16 {
        cells.iter().map(|c| c.row + c.rows).max().unwrap_or(0)
    }
}
