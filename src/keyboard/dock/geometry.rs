//! The tab groups of the tree, and the folded ones as per-frame shares of their splits.
use super::{Pane, collect_panes};
use eframe::egui;
use egui_tiles::{Container, Linear, LinearDir, Shares, Tile, TileId, Tiles, Tree};
use std::collections::HashSet;

/// Where a group's strip sits once folded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Top,
    Left,
    Right,
}

/// Tabs drawn as one group.
pub(super) struct Group {
    pub(super) tile: TileId,
    /// The tab drawn.
    pub(super) active: TileId,
    /// Sorted; the group's name in `Layout::folded`.
    pub(super) members: Vec<Pane>,
    pub(super) side: Side,
}

/// The groups drawn, in tree order.
pub(super) fn groups(tree: &Tree<Pane>) -> Vec<Group> {
    fn visit(tiles: &Tiles<Pane>, tile: TileId, side: Side, groups: &mut Vec<Group>) {
        match tiles.get_container(tile) {
            Some(Container::Tabs(tabs)) => {
                let Some(active) = tabs.next_active(tiles) else {
                    return;
                };
                if tiles.get_pane(&active).is_some() {
                    let mut members = vec![];
                    collect_panes(tiles, tile, &mut members);
                    members.sort_unstable();
                    groups.push(Group {
                        tile,
                        active,
                        members,
                        side,
                    });
                } else {
                    visit(tiles, active, Side::Top, groups);
                }
            }
            Some(Container::Linear(split)) => {
                let children = visible_children(tiles, split);
                for (index, &child) in children.iter().enumerate() {
                    let side = match split.dir {
                        LinearDir::Horizontal if index + 1 == children.len() => Side::Right,
                        LinearDir::Horizontal => Side::Left,
                        LinearDir::Vertical => Side::Top,
                    };
                    visit(tiles, child, side, groups);
                }
            }
            Some(Container::Grid(grid)) => {
                for &child in grid.children().filter(|&&t| tiles.is_visible_in_layout(t)) {
                    visit(tiles, child, Side::Top, groups);
                }
            }
            None => {}
        }
    }
    let mut found = vec![];
    if let Some(root) = tree.root.filter(|&t| tree.is_visible_in_layout(t)) {
        visit(&tree.tiles, root, Side::Top, &mut found);
    }
    found
}

fn visible_children(tiles: &Tiles<Pane>, split: &Linear) -> Vec<TileId> {
    (split.children.iter().copied())
        .filter(|&t| tiles.is_visible_in_layout(t))
        .collect()
}

/// The shares replaced for one frame, and the splits that may not be dragged meanwhile.
#[derive(Default)]
pub(super) struct Geometry {
    shares: Vec<(TileId, Shares)>,
    pub(super) fixed: HashSet<TileId>,
}

/// Gives each folded group the length of a tab bar along its split, the open ones the rest.
pub(super) fn apply(
    tree: &mut Tree<Pane>,
    folded: &HashSet<TileId>,
    size: egui::Vec2,
    bar: f32,
    gap: f32,
) -> Geometry {
    let mut original = Geometry::default();
    if let Some(root) = tree.root.filter(|_| !folded.is_empty()) {
        original.visit(&mut tree.tiles, folded, root, size, bar, gap);
    }
    original
}

impl Geometry {
    fn visit(
        &mut self,
        tiles: &mut Tiles<Pane>,
        folded: &HashSet<TileId>,
        tile: TileId,
        mut size: egui::Vec2,
        bar: f32,
        gap: f32,
    ) {
        match tiles.get_container(tile) {
            Some(Container::Linear(split)) => {
                let children = visible_children(tiles, split);
                let axis = usize::from(split.dir == LinearDir::Vertical);
                let available =
                    (size[axis] - gap * children.len().saturating_sub(1) as f32).max(0.0);
                let lengths = if children.iter().any(|t| folded.contains(t)) {
                    let lengths = folded_lengths(&split.shares, &children, folded, available, bar);
                    self.shares.push((tile, split.shares.clone()));
                    self.fixed.insert(tile);
                    if let Some(Tile::Container(Container::Linear(split))) = tiles.get_mut(tile) {
                        for (&t, &length) in children.iter().zip(&lengths) {
                            split.shares.set_share(t, length);
                        }
                    }
                    lengths
                } else {
                    split.shares.split(&children, available)
                };
                for (child, length) in children.into_iter().zip(lengths) {
                    size[axis] = length;
                    self.visit(tiles, folded, child, size, bar, gap);
                }
            }
            Some(Container::Tabs(tabs)) => {
                if let Some(child) = tabs.next_active(tiles).filter(|_| !folded.contains(&tile)) {
                    size.y = (size.y - bar).max(0.0);
                    self.visit(tiles, folded, child, size, bar, gap);
                }
            }
            Some(Container::Grid(_)) | None => {}
        }
    }
}

fn folded_lengths(
    shares: &Shares,
    children: &[TileId],
    folded: &HashSet<TileId>,
    available: f32,
    bar: f32,
) -> Vec<f32> {
    let open: Vec<_> = (children.iter().copied())
        .filter(|t| !folded.contains(t))
        .collect();
    let count = children.len() - open.len();
    let fixed = bar.min(available / count as f32);
    let free = (available - fixed * count as f32).max(0.0);
    let mut open_lengths = shares.split(&open, free).into_iter();
    let mut lengths: Vec<_> = (children.iter())
        .map(|t| {
            if folded.contains(t) {
                fixed
            } else {
                open_lengths.next().unwrap_or_default()
            }
        })
        .collect();
    // egui_tiles fills the split, so the last folded group takes what no open one does; its
    // strip still draws only a tab bar's length.
    if let Some(last) = lengths.last_mut().filter(|_| open.is_empty()) {
        *last += free;
    }
    lengths
}

/// Puts back the shares `apply` replaced.
pub(super) fn restore(tree: &mut Tree<Pane>, original: Geometry) {
    for (tile, mut shares) in original.shares {
        if let Some(Container::Linear(split)) = tree.tiles.get_container(tile) {
            // A drop onto a child may have wrapped it in a new split, which takes its share.
            for &child in &split.children {
                let old = tree.tiles.get_container(child).and_then(|wrapper| {
                    wrapper.children().find(|&&old| {
                        !split.children.contains(&old) && shares.iter().any(|(&k, _)| k == old)
                    })
                });
                if let Some(&old) = old {
                    shares.replace_with(old, child);
                }
            }
        }
        if let Some(Tile::Container(Container::Linear(split))) = tree.tiles.get_mut(tile) {
            split.shares = shares;
        }
    }
}
