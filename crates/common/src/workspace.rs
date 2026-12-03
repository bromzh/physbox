//! Shared floating menus, docked columns and compact clocks.
//!
//! Resize left/right columns by dragging their inner edges.
//! Distribute column height according to panel content; inter-panel separators
//! set manual heights. Floating windows resize from their corner and initially
//! open in free scene space.
use crate::ui::{CYAN, MUTED, PANEL_FILL, Tab};
use egui::{self, Pos2, Rect, Sense, Vec2};
use std::sync::{Arc, Mutex};

/// Default column width and drag limits.
pub const COLUMN_WIDTH: f32 = 310.0;
pub const COLUMN_MIN: f32 = 240.0;
pub const COLUMN_MAX: f32 = 560.0;
/// Minimum expanded-panel content height when space is scarce.
pub const MIN_CONTENT: f32 = 48.0;
/// Do not shrink the scene between columns below this width.
const SCENE_MIN: f32 = 320.0;
/// Gap between column panels containing the height separator.
const GAP: f32 = 6.0;
/// Floating-window clearance from scene edges and other windows.
const MARGIN: f32 = 8.0;
/// Minimum floating-window resize dimensions.
const FLOAT_MIN: Vec2 = Vec2::new(COLUMN_MIN, 96.0);

/// Menu semantics are independent of the physical model.
#[derive(Clone, Copy, Debug)]
pub enum Menu {
    Object,
    Preparation,
    Interaction,
    Appearance,
    Camera,
    Info,
    Debug,
}
impl Menu {
    pub const ALL: [Self; 7] = [
        Self::Object,
        Self::Preparation,
        Self::Interaction,
        Self::Appearance,
        Self::Camera,
        Self::Info,
        Self::Debug,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Self::Object => physbox_common::tr!("Object"),
            Self::Preparation => physbox_common::tr!("Preparation"),
            Self::Interaction => physbox_common::tr!("Interactions"),
            Self::Appearance => physbox_common::tr!("Display"),
            Self::Camera => physbox_common::tr!("Camera"),
            Self::Info => physbox_common::tr!("Information"),
            Self::Debug => physbox_common::tr!("Debug"),
        }
    }
    /// Growing content receives the free column remainder:
    /// particle card and hadron selection diagram.
    fn grows(self, tab: Tab) -> bool {
        matches!(self, Self::Info) || (tab == Tab::Hadron && matches!(self, Self::Object))
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dock {
    #[default]
    Floating,
    Left,
    Right,
}
impl Dock {
    const ALL: [Self; 3] = [Self::Left, Self::Floating, Self::Right];
    fn glyph(self) -> &'static str {
        match self {
            Self::Left => "←",
            Self::Floating => "◇",
            Self::Right => "→",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Left => physbox_common::tr!("Dock left"),
            Self::Floating => physbox_common::tr!("Floating window"),
            Self::Right => physbox_common::tr!("Dock right"),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuState {
    pub dock: Dock,
    pub open: bool,
    /// A collapsed panel shows only its title.
    pub collapsed: bool,
    /// Floating-window top-left position; `None` means not positioned yet.
    pub position: Option<[f32; 2]>,
    /// Corner-set floating size; `None` fits content.
    pub size: Option<[f32; 2]>,
    /// Separator-set column content height; `None` means automatic.
    pub height: Option<f32>,
}
/// Persistent placement of seven semantic menus and column widths for all three tabs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SavedLayout {
    /// Panel index: tab × 7 + menu.
    pub panels: [MenuState; 21],
    /// Left/right column width for each tab.
    pub columns: [[f32; 2]; 3],
}
impl Default for SavedLayout {
    fn default() -> Self {
        Self {
            panels: std::array::from_fn(|i| {
                let kind = i % 7;
                MenuState {
                    dock: match kind {
                        0 | 3 => Dock::Left,
                        4 | 5 => Dock::Right,
                        _ => Dock::Floating,
                    },
                    open: matches!(kind, 0 | 3 | 4 | 5),
                    collapsed: kind == Menu::Debug as usize,
                    position: None,
                    size: None,
                    height: None,
                }
            }),
            columns: [[COLUMN_WIDTH; 2]; 3],
        }
    }
}
/// UI and preferences storage share one small layout snapshot.
#[derive(bevy_ecs::prelude::Resource, Clone, Default)]
pub struct MenuLayout(pub Arc<Mutex<SavedLayout>>);
impl MenuLayout {
    pub fn new(saved: SavedLayout) -> Self {
        Self(Arc::new(Mutex::new(saved)))
    }
    pub fn snapshot(&self) -> SavedLayout {
        *self.0.lock().unwrap()
    }
}
fn shared_id() -> egui::Id {
    egui::Id::new("workspace-layout")
}
fn frame_id() -> egui::Id {
    egui::Id::new("workspace-frame")
}
fn measure_id(key: usize) -> egui::Id {
    egui::Id::new(("menu-measure", key))
}
fn rect_id(key: usize) -> egui::Id {
    egui::Id::new(("menu-rect", key))
}
/// Floating windows already drawn in the current pass.
fn claims_id() -> egui::Id {
    egui::Id::new("floating-claims")
}
/// Scene areas: `true` for this frame's collection, `false` for the previous frame.
fn reserved_id(next: bool) -> egui::Id {
    egui::Id::new(("scene-reserved", next))
}
fn time_rect(ctx: &egui::Context) -> Option<Rect> {
    ctx.data(|d| d.get_temp(egui::Id::new("time-overlay-rect")))
}
fn viewport(ctx: &egui::Context) -> Option<Rect> {
    ctx.data(|d| d.get_temp(egui::Id::new("workspace-viewport")))
}
fn tab_index(tab: Tab) -> usize {
    match tab {
        Tab::Multiscale => 0,
        Tab::Atom => 1,
        Tab::Hadron => 2,
    }
}
fn index(tab: Tab, menu: Menu) -> usize {
    tab_index(tab) * 7 + menu as usize
}
/// Panel measurements from the previous frame.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Measure {
    /// Unscrolled content height.
    natural: f32,
    /// Window height beyond content: frame, title and separator.
    chrome: f32,
    /// Collapsed-window height.
    header: f32,
    known: bool,
}
impl Default for Measure {
    fn default() -> Self {
        Self {
            natural: 120.0,
            chrome: 52.0,
            header: 40.0,
            known: false,
        }
    }
}
impl Measure {
    fn differs(self, other: Self) -> bool {
        self.known != other.known
            || (self.natural - other.natural).abs() > 0.5
            || (self.chrome - other.chrome).abs() > 0.5
            || (self.header - other.header).abs() > 0.5
    }
}
fn measure(ctx: &egui::Context, key: usize) -> Measure {
    ctx.data(|d| d.get_temp(measure_id(key)))
        .unwrap_or_default()
}
/// Docked-panel allocation: window top and content height.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Slot {
    top: f32,
    content: f32,
}
#[derive(Clone, Copy)]
struct Frame {
    tab: Tab,
    bounds: Rect,
    left: Rect,
    right: Rect,
    slots: [Option<Slot>; 7],
}
fn frame(ctx: &egui::Context) -> Frame {
    ctx.data(|d| d.get_temp::<Frame>(frame_id()))
        .unwrap_or(Frame {
            tab: Tab::Hadron,
            bounds: ctx.content_rect(),
            left: Rect::NOTHING,
            right: Rect::NOTHING,
            slots: [None; 7],
        })
}
pub fn attach(ctx: &egui::Context, layout: MenuLayout) {
    ctx.data_mut(|d| d.insert_temp(shared_id(), layout));
}
fn layout(ctx: &egui::Context) -> MenuLayout {
    ctx.data_mut(|d| {
        if let Some(v) = d.get_temp(shared_id()) {
            v
        } else {
            let v = MenuLayout::default();
            d.insert_temp(shared_id(), v.clone());
            v
        }
    })
}
/// No empty tab groups: show only supported operations.
fn available(tab: Tab, menu: Menu) -> bool {
    match tab {
        Tab::Multiscale => !matches!(menu, Menu::Preparation | Menu::Interaction),
        Tab::Atom => !matches!(menu, Menu::Debug),
        Tab::Hadron => !matches!(menu, Menu::Preparation),
    }
}
/// Column panel during height allocation.
#[derive(Clone, Copy, Debug)]
struct Item {
    natural: f32,
    manual: Option<f32>,
    grow: bool,
    collapsed: bool,
}
/// Divide column height among panel content regions.
/// Keep manual heights if they fit; otherwise shrink them proportionally.
/// Automatic panels receive natural height; when space is scarce,
/// large panels split the remainder equally and only those scroll.
/// Growing panels receive remaining space.
fn distribute(available: f32, items: &[Item]) -> Vec<f32> {
    let mut out = vec![0.0; items.len()];
    let expanded = |i: &usize| !items[*i].collapsed;
    let manual: Vec<usize> = (0..items.len())
        .filter(|i| expanded(i) && items[*i].manual.is_some())
        .collect();
    let mut auto: Vec<usize> = (0..items.len())
        .filter(|i| expanded(i) && items[*i].manual.is_none())
        .collect();
    let floor: f32 = auto
        .iter()
        .map(|&i| items[i].natural.clamp(0.0, MIN_CONTENT))
        .sum();
    let wanted: f32 = manual
        .iter()
        .map(|&i| items[i].manual.unwrap_or(0.0).max(MIN_CONTENT))
        .sum();
    let scale = if wanted > 0.0 {
        ((available - floor).max(0.0) / wanted).min(1.0)
    } else {
        1.0
    };
    for &i in &manual {
        out[i] = items[i].manual.unwrap_or(0.0).max(MIN_CONTENT) * scale;
    }
    let mut rest = (available - manual.iter().map(|&i| out[i]).sum::<f32>()).max(0.0);
    auto.sort_by(|a, b| items[*a].natural.total_cmp(&items[*b].natural));
    let mut fitted = true;
    for (n, &i) in auto.iter().enumerate() {
        let share = rest / (auto.len() - n) as f32;
        let natural = items[i].natural.max(0.0);
        if natural <= share {
            out[i] = natural;
            rest -= natural;
        } else {
            for &j in &auto[n..] {
                out[j] = share;
            }
            fitted = false;
            break;
        }
    }
    let growing: Vec<usize> = auto.iter().copied().filter(|&i| items[i].grow).collect();
    if fitted && !growing.is_empty() {
        for &i in &growing {
            out[i] += rest / growing.len() as f32;
        }
    }
    out
}
/// Column widths stay in [COLUMN_MIN, COLUMN_MAX]; in narrow windows,
/// shrink both proportionally to leave SCENE_MIN for the scene.
fn column_widths(total: f32, saved: [f32; 2], present: [bool; 2]) -> [f32; 2] {
    let mut widths = [0.0; 2];
    for i in 0..2 {
        if present[i] {
            widths[i] = saved[i].clamp(COLUMN_MIN, COLUMN_MAX);
        }
    }
    let excess = widths[0] + widths[1] + SCENE_MIN - total;
    let room: f32 = (0..2)
        .filter(|i| present[*i])
        .map(|i| widths[i] - COLUMN_MIN)
        .sum();
    if excess > 0.0 && room > 0.0 {
        let k = (excess / room).min(1.0);
        for i in 0..2 {
            if present[i] {
                widths[i] -= (widths[i] - COLUMN_MIN) * k;
            }
        }
    }
    widths
}
/// Reserve tab columns, lay out their panels and draw resize handles.
pub fn begin(root: &mut egui::Ui, tab: Tab) {
    let ctx = root.ctx().clone();
    let shared = layout(&ctx);
    let bounds = root.available_rect_before_wrap();
    let saved = shared.snapshot();
    let t = tab_index(tab);
    let docked = |dock: Dock| -> Vec<Menu> {
        Menu::ALL
            .into_iter()
            .filter(|m| {
                let s = saved.panels[index(tab, *m)];
                // Camera is a scene-corner block, not a column panel.
                available(tab, *m) && s.open && s.dock == dock && !matches!(m, Menu::Camera)
            })
            .collect()
    };
    let columns = [docked(Dock::Left), docked(Dock::Right)];
    let widths = column_widths(
        bounds.width(),
        saved.columns[t],
        columns.each_ref().map(|c| !c.is_empty()),
    );
    let mut sides = [Rect::NOTHING; 2];
    for (i, kinds) in columns.iter().enumerate() {
        if kinds.is_empty() {
            continue;
        }
        let id = egui::Id::new(("workspace-column", t, i));
        let panel = if i == 0 {
            egui::Panel::left(id)
        } else {
            egui::Panel::right(id)
        };
        sides[i] = panel
            .exact_size(widths[i])
            .resizable(false)
            .frame(egui::Frame::new().fill(PANEL_FILL))
            .show(root, |_| {})
            .response
            .rect;
    }
    let mut slots = [None; 7];
    ctx.data_mut(|d| d.insert_temp(report_id(), Vec::<PanelLayout>::new()));
    for (i, kinds) in columns.iter().enumerate() {
        if sides[i].is_finite() {
            column(&ctx, &shared, tab, sides[i], kinds, &saved, &mut slots);
            edge(&ctx, &shared, (t, i), sides[i], bounds.width(), widths);
        }
    }
    ctx.data_mut(|d| {
        let reserved = d
            .get_temp::<Vec<Rect>>(reserved_id(true))
            .unwrap_or_default();
        d.insert_temp(reserved_id(false), reserved);
        d.insert_temp(reserved_id(true), Vec::<Rect>::new());
        d.insert_temp(claims_id(), Vec::<(usize, Rect)>::new());
        d.insert_temp(
            frame_id(),
            Frame {
                tab,
                bounds,
                left: sides[0],
                right: sides[1],
                slots,
            },
        );
    });
}
fn report_id() -> egui::Id {
    egui::Id::new("workspace-layout-report")
}
/// Current-frame docked layout for final checks and reference captures.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelLayout {
    pub title: &'static str,
    /// Allocated content height.
    pub content: f32,
    /// Natural content height measured in the preceding frame.
    pub natural: f32,
    pub collapsed: bool,
    /// Unallocated free column remainder.
    pub column_free: f32,
}
impl PanelLayout {
    /// Content exceeds its allocation and scrolls.
    pub fn scrolls(&self) -> bool {
        !self.collapsed && self.natural > self.content + 1.0
    }
    /// Scrolling is justified only when no free column space remains.
    pub fn justified(&self) -> bool {
        !self.scrolls() || self.column_free < 1.0
    }
}
/// Latest-frame docked-panel layout of the active tab.
pub fn layout_report(ctx: &egui::Context) -> Vec<PanelLayout> {
    ctx.data(|d| d.get_temp(report_id())).unwrap_or_default()
}
/// Lay out docked column panels and draw separators between expanded ones.
fn column(
    ctx: &egui::Context,
    shared: &MenuLayout,
    tab: Tab,
    side: Rect,
    kinds: &[Menu],
    saved: &SavedLayout,
    slots: &mut [Option<Slot>; 7],
) {
    let keys: Vec<usize> = kinds.iter().map(|m| index(tab, *m)).collect();
    let measures: Vec<Measure> = keys.iter().map(|k| measure(ctx, *k)).collect();
    let items: Vec<Item> = kinds
        .iter()
        .zip(&keys)
        .zip(&measures)
        .map(|((kind, key), m)| Item {
            natural: m.natural,
            manual: saved.panels[*key].height,
            grow: kind.grows(tab),
            collapsed: saved.panels[*key].collapsed,
        })
        .collect();
    let chrome: Vec<f32> = items
        .iter()
        .zip(&measures)
        .map(|(item, m)| if item.collapsed { m.header } else { m.chrome })
        .collect();
    let free = side.height() - GAP * kinds.len() as f32 - chrome.iter().sum::<f32>();
    let heights = distribute(free, &items);
    let column_free = (free - heights.iter().sum::<f32>()).max(0.0);
    ctx.data_mut(|d| {
        let report = d.get_temp_mut_or_default::<Vec<PanelLayout>>(report_id());
        for (i, kind) in kinds.iter().enumerate() {
            report.push(PanelLayout {
                title: kind.title(),
                content: heights[i],
                natural: items[i].natural,
                collapsed: items[i].collapsed,
                column_free,
            });
        }
    });
    let mut top = side.top();
    let mut bottoms = Vec::with_capacity(kinds.len());
    for (i, kind) in kinds.iter().enumerate() {
        slots[*kind as usize] = Some(Slot {
            top,
            content: heights[i],
        });
        top += chrome[i] + heights[i];
        bottoms.push(top);
        top += GAP;
    }
    let expanded: Vec<usize> = (0..kinds.len()).filter(|i| !items[*i].collapsed).collect();
    for pair in expanded.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let y = bottoms[a] + GAP * 0.5;
        splitter(
            ctx,
            shared,
            [keys[a], keys[b]],
            [heights[a], heights[b]],
            Rect::from_min_max(
                Pos2::new(side.left() + MARGIN, y - 4.0),
                Pos2::new(side.right() - MARGIN, y + 4.0),
            ),
        );
    }
}
/// Thin handle overlay supporting drag and double-click.
fn handle(
    ctx: &egui::Context,
    id: egui::Id,
    rect: Rect,
    cursor: egui::CursorIcon,
    hint: &str,
) -> egui::Response {
    egui::Area::new(id)
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(rect.size(), Sense::click_and_drag());
            if response.hovered() || response.dragged() {
                ui.ctx().set_cursor_icon(cursor);
                let stroke = egui::Stroke::new(2.0, CYAN.gamma_multiply(0.7));
                if rect.width() > rect.height() {
                    ui.painter().hline(rect.x_range(), rect.center().y, stroke);
                } else {
                    ui.painter().vline(rect.center().x, rect.y_range(), stroke);
                }
            }
            response.on_hover_text(hint)
        })
        .inner
}
/// Pointer displacement from the initial handle press.
fn drag_offset(ctx: &egui::Context) -> Option<Vec2> {
    ctx.input(|i| Some(i.pointer.interact_pos()? - i.pointer.press_origin()?))
}
/// Separator between neighboring column panels reallocates their total height.
fn splitter(
    ctx: &egui::Context,
    shared: &MenuLayout,
    keys: [usize; 2],
    heights: [f32; 2],
    rect: Rect,
) {
    let id = egui::Id::new(("panel-splitter", keys));
    let response = handle(
        ctx,
        id,
        rect,
        egui::CursorIcon::ResizeVertical,
        physbox_common::tr!("Drag to redistribute height; double-click for automatic sizing"),
    );
    if response.double_clicked() {
        let mut saved = shared.0.lock().unwrap();
        for key in keys {
            saved.panels[key].height = None;
        }
    } else if response.drag_started() {
        ctx.data_mut(|d| d.insert_temp(id, heights));
    } else if response.dragged()
        && let (Some(start), Some(offset)) =
            (ctx.data(|d| d.get_temp::<[f32; 2]>(id)), drag_offset(ctx))
    {
        let total = start[0] + start[1];
        let floor = MIN_CONTENT.min(total * 0.5);
        let upper = (start[0] + offset.y).clamp(floor, total - floor);
        let mut saved = shared.0.lock().unwrap();
        saved.panels[keys[0]].height = Some(upper);
        saved.panels[keys[1]].height = Some(total - upper);
    }
}
/// The column's inner edge changes width for the current tab.
fn edge(
    ctx: &egui::Context,
    shared: &MenuLayout,
    (tab, side): (usize, usize),
    column: Rect,
    total: f32,
    widths: [f32; 2],
) {
    let x = if side == 0 {
        column.right()
    } else {
        column.left()
    };
    let id = egui::Id::new(("column-edge", tab, side));
    let response = handle(
        ctx,
        id,
        Rect::from_min_max(
            Pos2::new(x - 3.0, column.top()),
            Pos2::new(x + 3.0, column.bottom()),
        ),
        egui::CursorIcon::ResizeHorizontal,
        physbox_common::tr!("Drag to resize the column; double-click to restore the default"),
    );
    let width = if response.double_clicked() {
        Some(COLUMN_WIDTH)
    } else if response.drag_started() {
        ctx.data_mut(|d| d.insert_temp(id, widths[side]));
        None
    } else if response.dragged()
        && let (Some(start), Some(offset)) = (ctx.data(|d| d.get_temp::<f32>(id)), drag_offset(ctx))
    {
        let sign = if side == 0 { 1.0 } else { -1.0 };
        let limit = (total - SCENE_MIN - widths[1 - side]).clamp(COLUMN_MIN, COLUMN_MAX);
        Some((start + sign * offset.x).clamp(COLUMN_MIN, limit).round())
    } else {
        None
    };
    if let Some(width) = width {
        shared.0.lock().unwrap().columns[tab][side] = width;
    }
}
/// First free floating-window position: top to bottom, right to left.
/// Tall windows may shorten to `min_height` and scroll.
/// First avoid all obstacles, then only hard ones (clocks and other windows).
fn place(area: Rect, size: Vec2, min_height: f32, hard: &[Rect], soft: &[Rect]) -> Pos2 {
    let all: Vec<Rect> = hard.iter().chain(soft).copied().collect();
    for obstacles in [&all[..], hard] {
        let mut xs = vec![area.right() - size.x, area.left()];
        let mut ys = vec![area.top()];
        for o in obstacles {
            xs.push(o.left() - MARGIN - size.x);
            xs.push(o.right() + MARGIN);
            ys.push(o.bottom() + MARGIN);
        }
        xs.sort_by(|a, b| b.total_cmp(a));
        ys.sort_by(f32::total_cmp);
        for &y in &ys {
            let height = size.y.min(area.bottom() - y);
            if height < min_height.min(size.y) {
                continue;
            }
            for &x in &xs {
                let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(size.x, height));
                if area.contains_rect(rect) && obstacles.iter().all(|o| !o.intersects(rect)) {
                    return rect.min;
                }
            }
        }
    }
    Pos2::new((area.right() - size.x).max(area.left()), area.top())
}
/// Clocks, panel button, camera block and other floating windows:
/// a new window avoids covering them.
fn hard_obstacles(ctx: &egui::Context, tab: Tab, key: usize, saved: &SavedLayout) -> Vec<Rect> {
    let claims = ctx
        .data(|d| d.get_temp::<Vec<(usize, Rect)>>(claims_id()))
        .unwrap_or_default();
    let mut obstacles: Vec<Rect> = time_rect(ctx)
        .into_iter()
        .chain(ctx.data(|d| d.get_temp(egui::Id::new("panel-picker-rect"))))
        .chain(camera_rect(ctx))
        .collect();
    obstacles.extend(claims.iter().filter(|(k, _)| *k != key).map(|(_, r)| *r));
    for m in Menu::ALL {
        let k = index(tab, m);
        let s = saved.panels[k];
        if k != key
            && available(tab, m)
            && s.open
            && s.dock == Dock::Floating
            && s.position.is_some()
            && !claims.iter().any(|(c, _)| *c == k)
            && let Some(rect) = ctx.data(|d| d.get_temp::<Rect>(rect_id(k)))
        {
            obstacles.push(rect);
        }
    }
    obstacles
}
/// The scene marks areas (heading/log) to be avoided by new floating windows.
pub fn reserve(ctx: &egui::Context, rect: Rect) {
    if rect.is_positive() {
        ctx.data_mut(|d| {
            d.get_temp_mut_or_default::<Vec<Rect>>(reserved_id(true))
                .push(rect)
        });
    }
}
fn camera_rect_id() -> egui::Id {
    egui::Id::new("camera-block-rect")
}
fn camera_rect(ctx: &egui::Context) -> Option<Rect> {
    ctx.data(|d| d.get_temp(camera_rect_id()))
}
/// Camera is a compact upper-right scene block, below the time band
/// if they would overlap. The Camera checkbox in ☰ hides it.
pub fn camera_block<R>(
    ctx: &egui::Context,
    viewport: Rect,
    draw: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let key = index(frame(ctx).tab, Menu::Camera);
    if !layout(ctx).snapshot().panels[key].open {
        ctx.data_mut(|d| d.remove::<Rect>(camera_rect_id()));
        return None;
    }
    let size = camera_rect(ctx).map_or(Vec2::new(250.0, 64.0), |r| r.size());
    let right = viewport.right() - MARGIN;
    let mut top = viewport.top() + MARGIN;
    let corner = Rect::from_min_size(Pos2::new(right - size.x, top), size);
    if let Some(bar) = time_rect(ctx)
        && bar.intersects(corner.expand(MARGIN * 0.5))
    {
        top = bar.bottom() + MARGIN;
    }
    let out = egui::Area::new(egui::Id::new("camera-block"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::RIGHT_TOP)
        .fixed_pos(Pos2::new(right, top))
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(13, 19, 28, 185))
                .corner_radius(6.0)
                .inner_margin(6.0)
                .show(ui, draw)
                .inner
        });
    ctx.data_mut(|d| d.insert_temp(camera_rect_id(), out.response.rect));
    Some(out.inner)
}
/// One menu shell: floating window or column-docked window.
pub fn menu<R>(
    ctx: &egui::Context,
    kind: Menu,
    draw: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    panel(ctx, kind, 1.0, None, draw)
}
/// Menu with help: the title's ? button opens explanatory text,
/// leaving only settings, actions and readings in the panel itself.
pub fn menu_with_help<R>(
    ctx: &egui::Context,
    kind: Menu,
    help: impl FnOnce(&mut egui::Ui),
    draw: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    panel(ctx, kind, 1.0, Some(Box::new(help)), draw)
}
/// Full-catalog opacity applies both over the scene and in a docked column.
pub fn menu_with_opacity<R>(
    ctx: &egui::Context,
    kind: Menu,
    opacity: f32,
    draw: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    panel(ctx, kind, opacity, None, draw)
}
type Help<'a> = Option<Box<dyn FnOnce(&mut egui::Ui) + 'a>>;
fn panel<R>(
    ctx: &egui::Context,
    kind: Menu,
    opacity: f32,
    help: Help<'_>,
    draw: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let shared = layout(ctx);
    let frame = frame(ctx);
    let key = index(frame.tab, kind);
    let layout_now = shared.snapshot();
    let saved = layout_now.panels[key];
    // Draw the camera in the scene corner (`camera_block`), not as a panel.
    if !saved.open || matches!(kind, Menu::Camera) {
        return None;
    }
    let measured = measure(ctx, key);
    let side = match saved.dock {
        Dock::Left => frame.left,
        Dock::Right => frame.right,
        Dock::Floating => Rect::NOTHING,
    };
    let slot = frame.slots[kind as usize].filter(|_| side.is_finite());
    // Floating titles stay below clocks and camera controls when placed underneath;
    // both move down when the time band grows.
    let mut bounds = frame.bounds;
    if slot.is_none() {
        let mut bottom = time_rect(ctx).map_or(frame.bounds.top() + 48.0, |r| r.bottom());
        if let (Some(camera), Some(last)) = (
            camera_rect(ctx),
            ctx.data(|d| d.get_temp::<Rect>(rect_id(key))),
        ) && saved.position.is_some()
            && camera.x_range().intersects(last.x_range())
        {
            bottom = bottom.max(camera.bottom());
        }
        bounds.min.y = (bottom + MARGIN)
            .max(bounds.top())
            .min(bounds.bottom() - 40.0);
    }
    let area = viewport(ctx)
        .unwrap_or(frame.bounds)
        .intersect(bounds)
        .shrink(MARGIN);
    let width = match (slot, saved.size) {
        (Some(_), _) => side.width(),
        (None, Some([w, _])) => w,
        (None, None) => COLUMN_WIDTH,
    };
    let pos = match (slot, saved.position) {
        (Some(slot), _) => Pos2::new(side.left(), slot.top),
        (None, Some(position)) => Pos2::from(position),
        (None, None) => {
            let height = match (saved.collapsed, saved.size) {
                (true, _) => measured.header,
                (false, Some([_, h])) => h,
                (false, None) => measured.chrome + measured.natural,
            };
            let reserved = ctx
                .data(|d| d.get_temp::<Vec<Rect>>(reserved_id(false)))
                .unwrap_or_default();
            place(
                area,
                Vec2::new(width, height.min(area.height())),
                measured.header + 160.0,
                &hard_obstacles(ctx, frame.tab, key, &layout_now),
                &reserved,
            )
        }
    };
    // Content-fit windows stay within the scene; overflow scrolls.
    let (content, fill) = match (slot, saved.size) {
        (Some(slot), _) => (slot.content, true),
        (None, Some([_, h])) => ((h - measured.chrome).max(MIN_CONTENT), true),
        (None, None) => (
            measured
                .natural
                .min(area.bottom() - pos.y - measured.chrome)
                .max(MIN_CONTENT),
            false,
        ),
    };
    let id = egui::Id::new(("workspace-menu", key));
    let mut state = saved;
    let mut drag = Vec2::ZERO;
    let mut resize = None;
    let mut scroll = None;
    let inner_width = width - 18.0;
    let result = egui::Window::new(kind.title())
        .id(id)
        .title_bar(false)
        .constrain_to(bounds)
        .fixed_pos(pos)
        .movable(false)
        .resizable(false)
        .min_width(width)
        .max_width(width)
        .frame(
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(
                    PANEL_FILL.r(),
                    PANEL_FILL.g(),
                    PANEL_FILL.b(),
                    (255.0 * opacity.clamp(0.0, 1.0)) as u8,
                ))
                .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(48, 65, 80)))
                .corner_radius(5.0)
                .inner_margin(8.0),
        )
        .show(ctx, |ui| {
            // An isolated child UI prevents long formulas/rows from expanding outer width.
            let mut panel = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
                ui.cursor().min,
                Vec2::new(inner_width, content + 80.0),
            )));
            panel.set_clip_rect(panel.max_rect().intersect(ui.clip_rect()));
            // Docked windows have a column background, so background alpha alone
            // is insufficient; apply opacity to catalog controls too.
            panel.set_opacity(opacity.clamp(0.0, 1.0));
            drag = header(&mut panel, kind, &mut state, slot.is_none(), help);
            let inner = if state.collapsed {
                None
            } else {
                panel.separator();
                let mut scroller = egui::ScrollArea::vertical()
                    .id_salt(("menu-scroll", key))
                    .max_height(content)
                    .auto_shrink([false, !fill]);
                if fill {
                    scroller = scroller.min_scrolled_height(content);
                }
                let output = scroller.show(&mut panel, draw);
                scroll = Some((output.content_size.y, output.inner_rect.height()));
                Some(output.inner)
            };
            ui.allocate_space(Vec2::new(inner_width, panel.min_rect().height()));
            if slot.is_none() && !state.collapsed {
                resize = grip(ui, id, key);
            }
            inner
        });
    if let Some(output) = &result {
        let rect = output.response.rect;
        let mut now = measured;
        match scroll {
            Some((natural, view)) => {
                now.natural = natural;
                now.chrome = rect.height() - view;
            }
            None => now.header = rect.height(),
        }
        now.known = true;
        ctx.data_mut(|d| {
            if now.differs(measured) {
                d.insert_temp(measure_id(key), now);
            }
            d.insert_temp(rect_id(key), rect);
            d.insert_temp(egui::Id::new(("menu-max-height", key)), content);
            if slot.is_none() {
                d.get_temp_mut_or_default::<Vec<(usize, Rect)>>(claims_id())
                    .push((key, rect));
            }
        });
        if now.differs(measured) {
            ctx.request_repaint();
        }
        if slot.is_none() && state.dock == Dock::Floating && saved.dock == Dock::Floating {
            if saved.position.is_some() {
                // In the first frame egui does not know window size and may shift it from the edge;
                // do not persist that temporary position.
                if measured.known {
                    state.position = Some((rect.min + drag).into());
                }
            } else if measured.known && viewport(ctx).is_some() {
                // Position is chosen using measured size and no longer changes automatically.
                state.position = Some(rect.min.into());
            }
        }
    }
    if let Some(size) = resize {
        state.size = size.map(|s: Vec2| s.min(bounds.size()).max(FLOAT_MIN).into());
    }
    if state.dock != saved.dock {
        state.height = None;
    }
    let mut shared = shared.0.lock().unwrap();
    let current = &mut shared.panels[key];
    // The scene may have opened or closed a panel during rendering.
    if current.open != saved.open {
        state.open = current.open;
    }
    *current = state;
    result.and_then(|v| v.inner).flatten()
}
/// Title row: collapse, name, help, docking and close.
/// Name uses remaining width and is not clipped at minimum column width.
fn header(
    ui: &mut egui::Ui,
    kind: Menu,
    state: &mut MenuState,
    floating: bool,
    help: Help<'_>,
) -> Vec2 {
    let mut drag = Vec2::ZERO;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let arrow = ui
            .add(
                egui::Button::new(if state.collapsed { "▸" } else { "▾" })
                    .small()
                    .frame(false),
            )
            .on_hover_text(if state.collapsed {
                physbox_common::tr!("Expand panel")
            } else {
                physbox_common::tr!("Collapse panel")
            });
        if arrow.clicked() {
            state.collapsed = !state.collapsed;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Compact buttons leave room for the name even at minimum width.
            ui.spacing_mut().button_padding = Vec2::new(4.0, 1.0);
            if ui
                .small_button("×")
                .on_hover_text(physbox_common::tr!("Close panel"))
                .clicked()
            {
                state.open = false;
            }
            let current = state.dock;
            ui.menu_button(current.glyph(), |ui| {
                for dock in Dock::ALL {
                    if ui
                        .selectable_label(
                            dock == current,
                            format!("{}  {}", dock.glyph(), dock.label()),
                        )
                        .clicked()
                    {
                        state.dock = dock;
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text(physbox_common::tr!("Panel docking"));
            if let Some(help) = help {
                ui.menu_button("?", |ui| {
                    ui.set_max_width(360.0);
                    help(ui);
                })
                .response
                .on_hover_text(physbox_common::tr!("Help"));
            }
            let (rect, response) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), 22.0),
                Sense::click_and_drag(),
            );
            let galley = egui::WidgetText::from(egui::RichText::new(kind.title()).size(16.0))
                .into_galley(
                    ui,
                    Some(egui::TextWrapMode::Truncate),
                    rect.width(),
                    egui::TextStyle::Body,
                );
            ui.painter().galley(
                Pos2::new(rect.left(), rect.center().y - galley.size().y * 0.5),
                galley,
                ui.visuals().text_color(),
            );
            if response.double_clicked() {
                state.collapsed = !state.collapsed;
            }
            if floating {
                if response.dragged() && ui.ctx().current_pass_index() == 0 {
                    drag = ui.input(|i| i.pointer.delta());
                }
                response.on_hover_cursor(egui::CursorIcon::Grab);
            }
        });
    });
    drag
}
/// Floating-window corner: drag changes size;
/// double-click restores content-fit sizing (`Some(None)`).
fn grip(ui: &mut egui::Ui, id: egui::Id, key: usize) -> Option<Option<Vec2>> {
    let corner = ui.min_rect().max;
    let response = ui
        .interact(
            Rect::from_min_max(corner - Vec2::splat(14.0), corner),
            id.with("grip"),
            Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::ResizeNwSe)
        .on_hover_text(physbox_common::tr!(
            "Drag to resize; double-click to fit content"
        ));
    let color = if response.hovered() || response.dragged() {
        CYAN
    } else {
        MUTED.gamma_multiply(0.7)
    };
    for d in [4.0, 8.0, 12.0] {
        ui.painter().line_segment(
            [corner - Vec2::new(d, 0.0), corner - Vec2::new(0.0, d)],
            egui::Stroke::new(1.0, color),
        );
    }
    let start = id.with("grip-start");
    if response.double_clicked() {
        return Some(None);
    }
    if response.drag_started() {
        let size = ui
            .ctx()
            .data(|d| d.get_temp::<Rect>(rect_id(key)))
            .map_or(FLOAT_MIN, |r| r.size());
        ui.ctx().data_mut(|d| d.insert_temp(start, size));
    } else if response.dragged()
        && let (Some(size), Some(offset)) = (
            ui.ctx().data(|d| d.get_temp::<Vec2>(start)),
            drag_offset(ui.ctx()),
        )
    {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
        return Some(Some(size + offset));
    }
    None
}
/// Available content height lets diagrams fit without internal scrolling.
pub fn content_height(ctx: &egui::Context, kind: Menu) -> f32 {
    let tab = frame(ctx).tab;
    ctx.data(|d| d.get_temp(egui::Id::new(("menu-max-height", index(tab, kind)))))
        .unwrap_or(400.0)
}
/// Open a menu from a scene or catalog element.
pub fn set_open(ctx: &egui::Context, kind: Menu, open: bool) {
    let tab = frame(ctx).tab;
    layout(ctx).0.lock().unwrap().panels[index(tab, kind)].open = open;
}
/// Last-frame panel bounds; for Camera, its corner scene block.
pub fn menu_rect(ctx: &egui::Context, kind: Menu) -> Rect {
    let key = index(frame(ctx).tab, kind);
    if !layout(ctx).snapshot().panels[key].open {
        return Rect::NOTHING;
    }
    if matches!(kind, Menu::Camera) {
        return camera_rect(ctx).unwrap_or(Rect::NOTHING);
    }
    ctx.data(|d| d.get_temp(rect_id(key)).unwrap_or(Rect::NOTHING))
}
/// Shared clocks anchor to scene center without reserving a separate window band.
/// Identical playback operations; models apply stepping/reset to their own state.
#[derive(Default)]
pub struct TimeAction {
    pub step: bool,
    pub reset: bool,
}
pub fn time_bar(root: &mut egui::Ui, playing: &mut bool, speed: &mut f64) -> TimeAction {
    time_bar_ext(root, playing, speed, |_| {}, |_| {})
}
/// The tab's single time bar: playback, step and restart,
/// then tab controls—`inline` in the same row and `below` underneath
/// (physical clocks and event timeline).
pub fn time_bar_ext(
    root: &mut egui::Ui,
    playing: &mut bool,
    speed: &mut f64,
    inline: impl FnOnce(&mut egui::Ui),
    below: impl FnOnce(&mut egui::Ui),
) -> TimeAction {
    let mut action = TimeAction::default();
    bar(
        root,
        playing,
        speed,
        |ui| {
            action.step = ui.small_button(physbox_common::tr!("Step 1/60")).clicked();
            action.reset = ui
                .small_button(physbox_common::tr!("Restart"))
                .on_hover_text(physbox_common::tr!(
                    "Return to the prepared state; preserve camera and preferences"
                ))
                .clicked();
            inline(ui);
        },
        below,
    );
    action
}
/// Place clocks and extra actions in a compact translucent overlay.
pub fn time_bar_with(
    root: &mut egui::Ui,
    playing: &mut bool,
    speed: &mut f64,
    extra: impl FnOnce(&mut egui::Ui),
) {
    bar(root, playing, speed, extra, |_| {});
}
/// Wrap the bar row if the next `width`-wide element does not fit,
/// returning whether it wrapped. egui dropdowns do not wrap automatically and would
/// expand the bar beyond the scene. In a wrapping row, `available_width` is the
/// whole row width, so calculate remaining space from the cursor.
pub fn wrap_before(ui: &mut egui::Ui, width: f32) -> bool {
    let wrap = ui.max_rect().right() - ui.cursor().left() < width;
    if wrap {
        ui.end_row();
    }
    wrap
}
/// Scene heading top: normal `offset` from the scene top,
/// but at least 16 px below a grown time band.
pub fn heading_top(ctx: &egui::Context, scene: Rect, offset: f32) -> f32 {
    let nominal = scene.top() + offset;
    time_rect(ctx)
        .filter(|r| r.x_range().intersects(scene.x_range()) && r.top() < nominal)
        .map_or(nominal, |r| nominal.max(r.bottom() + 16.0))
}
fn bar(
    root: &mut egui::Ui,
    playing: &mut bool,
    speed: &mut f64,
    extra: impl FnOnce(&mut egui::Ui),
    below: impl FnOnce(&mut egui::Ui),
) {
    let viewport = root.available_rect_before_wrap();
    set_viewport(root.ctx(), viewport);
    let out = egui::Area::new(egui::Id::new("viewport-time"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_TOP)
        .fixed_pos(viewport.center_top() + Vec2::new(0.0, 8.0))
        .show(root.ctx(), |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(13, 19, 28, 185))
                .corner_radius(6.0)
                .inner_margin(6.0)
                .show(ui, |ui| {
                    ui.set_max_width((viewport.width() - 88.0).max(180.0));
                    ui.spacing_mut().slider_width = 90.0;
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button(if *playing {
                                physbox_common::tr!("|| Pause")
                            } else {
                                physbox_common::tr!("▶ Play")
                            })
                            .clicked()
                        {
                            *playing = !*playing;
                        }
                        for value in [0.25, 0.5, 1.0, 2.0, 4.0] {
                            if ui
                                .selectable_label(
                                    (*speed - value).abs() < 1e-6,
                                    format!("×{value}"),
                                )
                                .clicked()
                            {
                                *speed = value;
                            }
                        }
                        // egui does not wrap a slider/value pair; wrap it beforehand.
                        wrap_before(ui, ui.spacing().slider_width + 56.0);
                        ui.add(egui::Slider::new(speed, 0.25..=4.0).logarithmic(true));
                        extra(ui);
                    });
                    below(ui);
                });
        });
    root.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new("time-overlay-rect"), out.response.rect));
}

/// Scene-control hints: every camera supports mouse and A D / W S keys.
pub const CONTROL_HINTS: &str = "Mouse / A D: rotate · Wheel / W S: zoom · Space: pause";
/// Tab footer: model explanation left, identical control hints right.
/// Narrow windows wrap hints onto a second row rather than over the explanation.
pub fn footer(root: &mut egui::Ui, left: impl FnOnce(&mut egui::Ui)) {
    egui::Panel::bottom("workspace-footer")
        .resizable(false)
        .show(root, |ui| {
            let hints = egui::WidgetText::from(crate::i18n::translate(CONTROL_HINTS))
                .into_galley(
                    ui,
                    Some(egui::TextWrapMode::Extend),
                    f32::INFINITY,
                    egui::TextStyle::Body,
                )
                .size()
                .x;
            let fits = ui
                .horizontal(|ui| {
                    left(ui);
                    let fits = ui.available_width() >= hints + 12.0;
                    if fits {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(crate::i18n::translate(CONTROL_HINTS));
                        });
                    }
                    fits
                })
                .inner;
            if !fits {
                ui.add(egui::Label::new(crate::i18n::translate(CONTROL_HINTS)).wrap());
            }
        });
}
/// Current scene bounds: floating controls anchor here, not to the whole window.
pub fn set_viewport(ctx: &egui::Context, viewport: Rect) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("workspace-viewport"), viewport));
}
/// One button opens the available-panel list instead of a permanent band.
pub fn panel_picker(ctx: &egui::Context, viewport: Rect) {
    let tab = frame(ctx).tab;
    let out = egui::Area::new(egui::Id::new("panel-picker"))
        .order(egui::Order::Foreground)
        .fixed_pos(viewport.min + Vec2::splat(8.0))
        .show(ctx, |ui| {
            ui.menu_button("☰", |ui| {
                ui.label(physbox_common::tr!("Panels"));
                for kind in Menu::ALL {
                    if available(tab, kind) {
                        let shared = layout(ctx);
                        let mut state = shared.snapshot().panels[index(tab, kind)];
                        if ui.checkbox(&mut state.open, kind.title()).changed() {
                            shared.0.lock().unwrap().panels[index(tab, kind)] = state;
                        }
                    }
                }
            })
            .response
            .on_hover_text(physbox_common::tr!("Show / hide panels"));
        });
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("panel-picker-rect"), out.response.rect));
}
/// Hovering clocks must not rotate or pick objects behind them.
pub fn overlay_contains(ctx: &egui::Context, p: egui::Pos2) -> bool {
    time_rect(ctx).is_some_and(|r| r.contains(p))
}

pub fn active(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<Frame>(frame_id()).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn draw_sized(
        ctx: &egui::Context,
        tab: Tab,
        size: Vec2,
        events: Vec<egui::Event>,
        playing: &mut bool,
        speed: &mut f64,
    ) -> (egui::FullOutput, Rect) {
        let mut scene = Rect::NOTHING;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                ..Default::default()
            },
            |ui| {
                begin(ui, tab);
                scene = ui.available_rect_before_wrap();
                time_bar(ui, playing, speed);
                panel_picker(ui.ctx(), scene);
                // Scene heading as marked by the tabs.
                reserve(
                    ui.ctx(),
                    Rect::from_min_size(scene.min + Vec2::new(20.0, 60.0), Vec2::new(300.0, 80.0)),
                );
                for kind in Menu::ALL {
                    if available(tab, kind) {
                        menu(ui.ctx(), kind, |ui| {
                            for _ in 0..16 {
                                ui.label("Content");
                            }
                        });
                    }
                }
            },
        );
        out.textures_delta.clear();
        (out, scene)
    }
    fn draw(
        ctx: &egui::Context,
        tab: Tab,
        events: Vec<egui::Event>,
        playing: &mut bool,
        speed: &mut f64,
    ) -> (egui::FullOutput, Rect) {
        draw_sized(ctx, tab, Vec2::new(1440.0, 1000.0), events, playing, speed)
    }
    fn press(pos: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }
    fn click(ctx: &egui::Context, tab: Tab, pos: egui::Pos2, playing: &mut bool, speed: &mut f64) {
        for pressed in [true, false] {
            draw(
                ctx,
                tab,
                vec![egui::Event::PointerMoved(pos), press(pos, pressed)],
                playing,
                speed,
            );
        }
    }
    /// Drag the pointer from `from` to `to`, then release.
    fn drag(ctx: &egui::Context, tab: Tab, from: Pos2, to: Pos2) {
        let (mut playing, mut speed) = (false, 1.0);
        for events in [
            vec![egui::Event::PointerMoved(from), press(from, true)],
            vec![egui::Event::PointerMoved((from + to.to_vec2()) / 2.0)],
            vec![egui::Event::PointerMoved(to)],
            vec![press(to, false)],
        ] {
            draw(ctx, tab, events, &mut playing, &mut speed);
        }
    }
    fn text(out: &egui::FullOutput, needle: &str) -> egui::Pos2 {
        out.shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == needle => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {needle}"))
    }
    /// Layout with one open panel.
    fn single(key: usize, state: MenuState) -> MenuLayout {
        let mut saved = SavedLayout::default();
        for state in &mut saved.panels {
            state.open = false;
        }
        saved.panels[key] = state;
        MenuLayout::new(saved)
    }
    fn floating_at(position: [f32; 2]) -> MenuState {
        MenuState {
            open: true,
            dock: Dock::Floating,
            collapsed: false,
            position: Some(position),
            size: None,
            height: None,
        }
    }
    /// Context with application fonts/spacing: panel heights depend on text dimensions.
    fn styled() -> egui::Context {
        let ctx = egui::Context::default();
        crate::ui::style(&ctx);
        ctx
    }
    fn item(natural: f32, grow: bool) -> Item {
        Item {
            natural,
            manual: None,
            grow,
            collapsed: false,
        }
    }
    #[test]
    fn top_time_buttons_work_for_all_three_tabs_and_menus_do_not_overlap_scene() {
        for tab in [Tab::Multiscale, Tab::Atom, Tab::Hadron] {
            let ctx = egui::Context::default();
            let mut playing = true;
            let mut speed = 1.0;
            draw(&ctx, tab, vec![], &mut playing, &mut speed);
            let (out, scene) = draw(&ctx, tab, vec![], &mut playing, &mut speed);
            click(&ctx, tab, text(&out, "×4"), &mut playing, &mut speed);
            assert_eq!(speed, 4.0);
            let (out, _) = draw(&ctx, tab, vec![], &mut playing, &mut speed);
            click(&ctx, tab, text(&out, "|| Pause"), &mut playing, &mut speed);
            assert!(!playing);
            let time_rect = time_rect(&ctx).unwrap();
            assert!(
                (time_rect.center().x - scene.center().x).abs() < 2.0,
                "{time_rect:?} {scene:?}"
            );
            assert!(time_rect.width() < scene.width());
            for menu in [Menu::Object, Menu::Appearance, Menu::Camera, Menu::Info] {
                assert!(
                    !scene.intersect(menu_rect(&ctx, menu)).is_positive(),
                    "{tab:?} {menu:?}: scene {scene:?}, menu {:?}",
                    menu_rect(&ctx, menu)
                );
            }
        }
    }
    #[test]
    fn menus_pin_to_either_side_and_return_to_their_saved_floating_position() {
        let ctx = egui::Context::default();
        let mut playing = true;
        let mut speed = 1.0;
        let shared = single(0, floating_at([440.0, 170.0]));
        attach(&ctx, shared.clone());
        for dock in [Dock::Left, Dock::Right, Dock::Floating] {
            draw(&ctx, Tab::Multiscale, vec![], &mut playing, &mut speed);
            let current = shared.snapshot().panels[0].dock;
            let (out, _) = draw(&ctx, Tab::Multiscale, vec![], &mut playing, &mut speed);
            click(
                &ctx,
                Tab::Multiscale,
                text(&out, current.glyph()),
                &mut playing,
                &mut speed,
            );
            let (out, _) = draw(&ctx, Tab::Multiscale, vec![], &mut playing, &mut speed);
            let option = format!("{}  {}", dock.glyph(), dock.label());
            click(
                &ctx,
                Tab::Multiscale,
                text(&out, &option),
                &mut playing,
                &mut speed,
            );
            draw(&ctx, Tab::Multiscale, vec![], &mut playing, &mut speed);
            let (_, scene) = draw(&ctx, Tab::Multiscale, vec![], &mut playing, &mut speed);
            assert_eq!(shared.snapshot().panels[0].dock, dock);
            let rect = menu_rect(&ctx, Menu::Object);
            if dock == Dock::Floating {
                assert!(
                    (rect.left() - 440.0).abs() < 3.0,
                    "rect {rect:?}, saved {:?}",
                    shared.snapshot().panels[0]
                );
            } else {
                assert!(!rect.intersect(scene).is_positive());
            }
        }
    }
    #[test]
    fn oversized_contents_cannot_widen_pinned_panels_and_picker_opens_preparation() {
        let ctx = egui::Context::default();
        let shared = MenuLayout::default();
        attach(&ctx, shared.clone());
        let mut playing = true;
        let mut speed = 1.0;
        draw(&ctx, Tab::Atom, vec![], &mut playing, &mut speed);
        let (out, _) = draw(&ctx, Tab::Atom, vec![], &mut playing, &mut speed);
        click(&ctx, Tab::Atom, text(&out, "☰"), &mut playing, &mut speed);
        let (out, _) = draw(&ctx, Tab::Atom, vec![], &mut playing, &mut speed);
        click(
            &ctx,
            Tab::Atom,
            text(&out, "Preparation"),
            &mut playing,
            &mut speed,
        );
        assert!(shared.snapshot().panels[index(Tab::Atom, Menu::Preparation)].open);
        // A 1200-wide internal formula/row does not change window geometry.
        for _ in 0..4 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(1440.0, 1000.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    begin(ui, Tab::Atom);
                    for kind in [Menu::Object, Menu::Appearance] {
                        menu(ui.ctx(), kind, |ui| {
                            ui.allocate_exact_size(Vec2::new(1200.0, 80.0), egui::Sense::hover());
                        });
                    }
                },
            );
            out.textures_delta.clear();
        }
        for kind in [Menu::Object, Menu::Appearance] {
            assert!((menu_rect(&ctx, kind).width() - COLUMN_WIDTH).abs() < 0.1);
        }
    }
    #[test]
    fn floating_window_moves_by_its_title_and_keeps_the_saved_position() {
        let ctx = egui::Context::default();
        let shared = single(0, floating_at([440.0, 170.0]));
        attach(&ctx, shared.clone());
        let mut playing = true;
        let mut speed = 1.0;
        draw(&ctx, Tab::Multiscale, vec![], &mut playing, &mut speed);
        let (out, _) = draw(&ctx, Tab::Multiscale, vec![], &mut playing, &mut speed);
        let pos = text(&out, "Object");
        drag(&ctx, Tab::Multiscale, pos, pos + Vec2::new(90.0, 40.0));
        let actual = shared.snapshot().panels[0].position.unwrap();
        assert!(
            (actual[0] - 530.0).abs() < 2.0 && (actual[1] - 210.0).abs() < 2.0,
            "{actual:?}"
        );
    }
    #[test]
    fn playback_fits_one_centered_row_between_two_toolbars_at_1280() {
        let ctx = egui::Context::default();
        let viewport = Rect::from_min_size(egui::pos2(310.0, 51.0), Vec2::new(660.0, 700.0));
        for _ in 0..4 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(1280.0, 850.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    let mut scene = ui.new_child(egui::UiBuilder::new().max_rect(viewport));
                    time_bar(&mut scene, &mut true, &mut 1.0);
                },
            );
            out.textures_delta.clear();
        }
        let rect = time_rect(&ctx).unwrap();
        assert!(rect.height() < 48.0, "{rect:?}");
        assert!((rect.center().x - viewport.center().x).abs() < 2.0);
        assert!(rect.width() < viewport.width());
        // A single-row band does not shift the scene heading.
        assert_eq!(heading_top(&ctx, viewport, 68.0), viewport.top() + 68.0);
    }
    #[test]
    fn time_bar_wraps_its_slider_in_a_narrow_scene() {
        let ctx = styled();
        let viewport = Rect::from_min_size(egui::pos2(300.0, 51.0), Vec2::new(420.0, 600.0));
        for _ in 0..3 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(1024.0, 768.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    let mut scene = ui.new_child(egui::UiBuilder::new().max_rect(viewport));
                    time_bar(&mut scene, &mut true, &mut 1.0);
                },
            );
            out.textures_delta.clear();
        }
        let bar = time_rect(&ctx).unwrap();
        assert!(
            bar.width() <= viewport.width() - 88.0 + 12.0 + 0.5,
            "{bar:?} exceeds limit in viewport {viewport:?}"
        );
        // The ☰ button lies 8–36 px from the scene's left edge.
        assert!(bar.left() > viewport.left() + 36.0, "{bar:?} overlaps ☰");
    }
    #[test]
    fn wide_tab_controls_wrap_instead_of_widening_the_bar() {
        let ctx = styled();
        let viewport = Rect::from_min_size(egui::pos2(310.0, 51.0), Vec2::new(520.0, 600.0));
        for _ in 0..3 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(1140.0, 768.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    let mut scene = ui.new_child(egui::UiBuilder::new().max_rect(viewport));
                    time_bar_ext(
                        &mut scene,
                        &mut true,
                        &mut 1.0,
                        |ui| {
                            // The row is nearly full: only 40 px remains for a dropdown.
                            let rest = ui.max_rect().right() - ui.cursor().left() - 40.0;
                            ui.allocate_exact_size(Vec2::new(rest.max(0.0), 20.0), Sense::hover());
                            assert!(wrap_before(ui, 120.0), "40 px is not enough for the list");
                            egui::ComboBox::from_id_salt("probe")
                                .width(105.0)
                                .selected_text("Auto decay clock")
                                .show_ui(ui, |_| {});
                        },
                        |_| {},
                    );
                },
            );
            out.textures_delta.clear();
        }
        let bar = time_rect(&ctx).unwrap();
        // Content limit is scene width minus 88 px, plus 6 px frame margins.
        assert!(
            bar.width() <= viewport.width() - 88.0 + 12.0 + 0.5,
            "{bar:?} exceeds limit in viewport {viewport:?}"
        );
        assert!(
            viewport.contains_rect(bar),
            "{bar:?} is wider than viewport {viewport:?}"
        );
    }
    #[test]
    fn tab_controls_live_inside_the_time_bar_and_headings_move_below_it() {
        let ctx = styled();
        let viewport = Rect::from_min_size(egui::pos2(310.0, 51.0), Vec2::new(746.0, 600.0));
        let (mut inline, mut below) = (Rect::NOTHING, Rect::NOTHING);
        let mut action = TimeAction::default();
        for _ in 0..3 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(1366.0, 768.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    let mut scene = ui.new_child(egui::UiBuilder::new().max_rect(viewport));
                    action = time_bar_ext(
                        &mut scene,
                        &mut true,
                        &mut 1.0,
                        |ui| inline = ui.button("inline-probe").rect,
                        |ui| below = ui.label("below-probe").rect,
                    );
                },
            );
            out.textures_delta.clear();
        }
        let bar = time_rect(&ctx).unwrap();
        assert!(
            bar.contains_rect(inline) && bar.contains_rect(below),
            "{bar:?}"
        );
        assert!(below.top() >= inline.bottom(), "{inline:?} {below:?}");
        assert!(!action.step && !action.reset);
        // A taller bar lowers the heading; a scene away from the bar keeps its offset.
        assert!(heading_top(&ctx, viewport, 68.0) >= bar.bottom() + 15.9);
        let aside = Rect::from_min_size(egui::pos2(2000.0, 51.0), Vec2::new(500.0, 600.0));
        assert_eq!(heading_top(&ctx, aside, 68.0), aside.top() + 68.0);
    }
    #[test]
    fn catalog_transparency_changes_pinned_and_floating_content() {
        for dock in [Dock::Left, Dock::Floating] {
            let render = |opacity| {
                let ctx = egui::Context::default();
                attach(
                    &ctx,
                    single(
                        index(Tab::Hadron, Menu::Object),
                        MenuState {
                            dock,
                            ..floating_at([350.0, 100.0])
                        },
                    ),
                );
                let mut observed = None;
                for _ in 0..4 {
                    let mut out = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(
                                egui::Pos2::ZERO,
                                Vec2::new(1000.0, 700.0),
                            )),
                            ..Default::default()
                        },
                        |ui| {
                            begin(ui, Tab::Hadron);
                            menu_with_opacity(ui.ctx(), Menu::Object, opacity, |ui| {
                                ui.label("catalog-probe");
                            });
                        },
                    );
                    out.textures_delta.clear();
                    for s in out.shapes {
                        if let egui::Shape::Text(t) = s.shape
                            && t.galley.text() == "catalog-probe"
                        {
                            observed = Some(f32::from(t.fallback_color.a()));
                        }
                    }
                }
                observed.unwrap()
            };
            assert!(render(0.1) < render(1.0) * 0.2);
        }
    }
    #[test]
    fn column_height_goes_to_contents_then_to_growing_panels() {
        // Everything fits: every panel receives its height; growing panels receive the remainder.
        assert_eq!(
            distribute(400.0, &[item(100.0, false), item(50.0, true)]),
            [100.0, 300.0]
        );
        // Without growing panels the remainder stays empty rather than stretching settings.
        assert_eq!(
            distribute(400.0, &[item(100.0, false), item(50.0, false)]),
            [100.0, 50.0]
        );
    }
    #[test]
    fn only_overflowing_panels_share_a_short_column() {
        let heights = distribute(
            450.0,
            &[item(50.0, false), item(500.0, false), item(400.0, true)],
        );
        assert_eq!(heights, [50.0, 200.0, 200.0]);
        // Small panels do not scroll; large panels split the remainder equally.
        assert!(heights.iter().sum::<f32>() <= 450.0 + 1e-3);
    }
    #[test]
    fn collapsed_and_manual_panels_keep_their_share() {
        let collapsed = Item {
            collapsed: true,
            ..item(300.0, false)
        };
        assert_eq!(
            distribute(300.0, &[collapsed, item(100.0, true)]),
            [0.0, 300.0]
        );
        let manual = Item {
            manual: Some(80.0),
            ..item(300.0, false)
        };
        assert_eq!(
            distribute(400.0, &[manual, item(100.0, true)]),
            [80.0, 320.0]
        );
        // Oversized manual heights shrink to leave room for an automatic panel.
        let big = Item {
            manual: Some(500.0),
            ..item(600.0, false)
        };
        let heights = distribute(400.0, &[big, big, item(100.0, false)]);
        assert!((heights[0] - 176.0).abs() < 0.01 && (heights[1] - 176.0).abs() < 0.01);
        assert!((heights[2] - MIN_CONTENT).abs() < 0.01, "{heights:?}");
    }
    #[test]
    fn collapsed_panel_keeps_only_its_header_and_neighbours_move_up() {
        let ctx = styled();
        let shared = MenuLayout::default();
        attach(&ctx, shared.clone());
        let (mut playing, mut speed) = (false, 1.0);
        for _ in 0..3 {
            draw(&ctx, Tab::Hadron, vec![], &mut playing, &mut speed);
        }
        // Hadron's left column: growing Object above Display.
        let object = menu_rect(&ctx, Menu::Object);
        let appearance = menu_rect(&ctx, Menu::Appearance);
        let (out, _) = draw(&ctx, Tab::Hadron, vec![], &mut playing, &mut speed);
        let arrow = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "▾" => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .find(|p| appearance.contains(*p))
            .unwrap();
        click(&ctx, Tab::Hadron, arrow, &mut playing, &mut speed);
        let saved = shared.snapshot();
        assert!(saved.panels[index(Tab::Hadron, Menu::Appearance)].collapsed);
        for _ in 0..3 {
            draw(&ctx, Tab::Hadron, vec![], &mut playing, &mut speed);
        }
        let collapsed = menu_rect(&ctx, Menu::Appearance);
        let grown = menu_rect(&ctx, Menu::Object);
        assert!(collapsed.height() < 60.0, "{collapsed:?}");
        // Freed space goes to growing Object, keeping the column full.
        assert!(
            grown.height() > object.height() + 50.0,
            "{object:?} -> {grown:?}"
        );
        assert!((collapsed.bottom() - appearance.bottom()).abs() < 2.0);
    }
    #[test]
    fn camera_is_a_corner_block_under_a_tall_time_bar_and_windows_stay_below_it() {
        let ctx = styled();
        let shared = single(
            index(Tab::Hadron, Menu::Interaction),
            floating_at([700.0, 60.0]),
        );
        shared.0.lock().unwrap().panels[index(Tab::Hadron, Menu::Camera)].open = true;
        attach(&ctx, shared.clone());
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0));
        let frame = |tall: bool| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    begin(ui, Tab::Hadron);
                    menu(ui.ctx(), Menu::Interaction, |ui| {
                        ui.label("Content");
                    });
                    let scene = ui.available_rect_before_wrap();
                    time_bar_ext(
                        ui,
                        &mut true,
                        &mut 1.0,
                        |_| {},
                        |ui| {
                            if tall {
                                // The maximum-width band reaches the camera corner.
                                let width = ui.max_rect().width();
                                ui.allocate_exact_size(Vec2::new(width, 80.0), Sense::hover());
                            }
                        },
                    );
                    camera_block(ui.ctx(), scene, |ui| {
                        ui.label("camera-probe");
                    });
                },
            );
            out.textures_delta.clear();
        };
        for _ in 0..4 {
            frame(true);
        }
        // The first frame with unknown size does not move the saved edge position.
        let saved = shared.snapshot().panels[index(Tab::Hadron, Menu::Interaction)];
        assert!(
            (saved.position.unwrap()[0] - (screen.right() - COLUMN_WIDTH)).abs() < 1.0,
            "{saved:?}"
        );
        let bar = time_rect(&ctx).unwrap();
        let camera = menu_rect(&ctx, Menu::Camera);
        let window = menu_rect(&ctx, Menu::Interaction);
        assert!(
            camera.top() >= bar.bottom(),
            "{camera:?} underneath band {bar:?}"
        );
        assert!((camera.right() - (screen.right() - MARGIN)).abs() < 1.0);
        assert!(
            !window.intersects(camera),
            "{window:?} underneath camera {camera:?}"
        );
        assert!(
            !window.intersects(bar),
            "{window:?} underneath band {bar:?}"
        );
        // Camera is not a column panel; the Camera checkbox hides its block.
        assert!(menu(&ctx, Menu::Camera, |_| ()).is_none());
        shared.0.lock().unwrap().panels[index(Tab::Hadron, Menu::Camera)].open = false;
        frame(true);
        assert!(
            camera_rect(&ctx).is_none(),
            "hidden camera block is not drawn"
        );
    }
    #[test]
    fn footer_hints_never_overlap_the_model_note() {
        for (width, same_row) in [(1200.0, true), (420.0, false)] {
            let ctx = styled();
            let mut output = None;
            for _ in 0..2 {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 300.0))),
                        ..Default::default()
                    },
                    |ui| {
                        footer(ui, |ui| {
                            ui.label("Effective model · arbitrary units");
                        });
                    },
                );
                out.textures_delta.clear();
                output = Some(out);
            }
            let find = |needle: &str| {
                output
                    .as_ref()
                    .unwrap()
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.text() == needle => {
                            Some(Rect::from_min_size(t.pos, t.galley.size()))
                        }
                        _ => None,
                    })
                    .unwrap()
            };
            let note = find("Effective model · arbitrary units");
            let hints = find(CONTROL_HINTS);
            assert!(!note.intersects(hints), "{width}: {note:?} / {hints:?}");
            assert_eq!(
                (hints.center().y - note.center().y).abs() < 2.0,
                same_row,
                "{width}: {note:?} / {hints:?}"
            );
        }
    }
    #[test]
    fn layout_report_scrolls_only_in_full_columns() {
        for (height, expect_scroll) in [(1600.0, false), (420.0, true)] {
            let ctx = styled();
            attach(&ctx, MenuLayout::default());
            let (mut playing, mut speed) = (false, 1.0);
            for _ in 0..3 {
                draw_sized(
                    &ctx,
                    Tab::Multiscale,
                    Vec2::new(1440.0, height),
                    vec![],
                    &mut playing,
                    &mut speed,
                );
            }
            let report = layout_report(&ctx);
            assert!(!report.is_empty());
            assert!(report.iter().all(PanelLayout::justified), "{report:?}");
            assert_eq!(
                report.iter().any(PanelLayout::scrolls),
                expect_scroll,
                "{height}: {report:?}"
            );
        }
    }
    #[test]
    fn pinned_panels_fit_their_contents_without_scrolling() {
        let ctx = styled();
        attach(&ctx, MenuLayout::default());
        let (mut playing, mut speed) = (false, 1.0);
        for _ in 0..3 {
            draw(&ctx, Tab::Multiscale, vec![], &mut playing, &mut speed);
        }
        for kind in [Menu::Object, Menu::Appearance] {
            let key = index(Tab::Multiscale, kind);
            let m = measure(&ctx, key);
            let content: f32 = ctx
                .data(|d| d.get_temp(egui::Id::new(("menu-max-height", key))))
                .unwrap();
            assert!(
                m.known && content + 0.5 >= m.natural,
                "{kind:?}: {m:?} in {content}"
            );
        }
    }
    #[test]
    fn column_edge_changes_width_per_tab_within_limits() {
        let ctx = styled();
        let shared = MenuLayout::default();
        attach(&ctx, shared.clone());
        let (mut playing, mut speed) = (false, 1.0);
        for _ in 0..2 {
            draw(&ctx, Tab::Multiscale, vec![], &mut playing, &mut speed);
        }
        let edge = Pos2::new(COLUMN_WIDTH, 500.0);
        drag(&ctx, Tab::Multiscale, edge, edge + Vec2::new(100.0, 0.0));
        let saved = shared.snapshot();
        assert!(
            (saved.columns[0][0] - 410.0).abs() < 1.5,
            "{:?}",
            saved.columns
        );
        assert_eq!(saved.columns[1], [COLUMN_WIDTH; 2]);
        draw(&ctx, Tab::Multiscale, vec![], &mut playing, &mut speed);
        assert!((menu_rect(&ctx, Menu::Object).width() - 410.0).abs() < 1.5);
        // The right column cannot shrink below its minimum.
        let right = Pos2::new(1440.0 - COLUMN_WIDTH, 500.0);
        drag(&ctx, Tab::Multiscale, right, right + Vec2::new(400.0, 0.0));
        assert_eq!(shared.snapshot().columns[0][1], COLUMN_MIN);
        // Double-click restores default width.
        let edge = Pos2::new(410.0, 500.0);
        for _ in 0..2 {
            click(&ctx, Tab::Multiscale, edge, &mut playing, &mut speed);
        }
        assert_eq!(shared.snapshot().columns[0][0], COLUMN_WIDTH);
    }
    #[test]
    fn splitter_moves_height_between_neighbours_and_double_click_restores_auto() {
        let ctx = styled();
        let shared = MenuLayout::default();
        attach(&ctx, shared.clone());
        let (mut playing, mut speed) = (false, 1.0);
        for _ in 0..3 {
            draw(&ctx, Tab::Multiscale, vec![], &mut playing, &mut speed);
        }
        let object = menu_rect(&ctx, Menu::Object);
        let gap = Pos2::new(object.center().x, object.bottom() + GAP * 0.5);
        drag(&ctx, Tab::Multiscale, gap, gap + Vec2::new(0.0, -40.0));
        let saved = shared.snapshot();
        let [upper, lower] = [Menu::Object, Menu::Appearance]
            .map(|m| saved.panels[index(Tab::Multiscale, m)].height.unwrap());
        draw(&ctx, Tab::Multiscale, vec![], &mut playing, &mut speed);
        let shrunk = menu_rect(&ctx, Menu::Object);
        assert!(
            (shrunk.height() - (object.height() - 40.0)).abs() < 3.0,
            "{object:?} -> {shrunk:?}"
        );
        assert!(upper > MIN_CONTENT && lower > upper);
        let gap = Pos2::new(shrunk.center().x, shrunk.bottom() + GAP * 0.5);
        for _ in 0..2 {
            click(&ctx, Tab::Multiscale, gap, &mut playing, &mut speed);
        }
        let saved = shared.snapshot();
        assert!(
            saved.panels[index(Tab::Multiscale, Menu::Object)]
                .height
                .is_none()
        );
        assert!(
            saved.panels[index(Tab::Multiscale, Menu::Appearance)]
                .height
                .is_none()
        );
    }
    #[test]
    fn floating_window_resizes_by_its_corner_and_remembers_the_size() {
        let ctx = styled();
        let shared = single(0, floating_at([440.0, 170.0]));
        attach(&ctx, shared.clone());
        let (mut playing, mut speed) = (false, 1.0);
        for _ in 0..3 {
            draw(&ctx, Tab::Multiscale, vec![], &mut playing, &mut speed);
        }
        let before = menu_rect(&ctx, Menu::Object);
        let corner = before.max - Vec2::splat(12.0);
        drag(
            &ctx,
            Tab::Multiscale,
            corner,
            corner + Vec2::new(60.0, -80.0),
        );
        let size = shared.snapshot().panels[0].size.unwrap();
        assert!(
            (size[0] - (before.width() + 60.0)).abs() < 2.0,
            "{before:?} {size:?}"
        );
        assert!(
            (size[1] - (before.height() - 80.0)).abs() < 2.0,
            "{before:?} {size:?}"
        );
        draw(&ctx, Tab::Multiscale, vec![], &mut playing, &mut speed);
        let after = menu_rect(&ctx, Menu::Object);
        assert!(
            (after.size() - Vec2::from(size)).length() < 3.0,
            "{after:?} {size:?}"
        );
    }
    #[test]
    fn new_floating_windows_avoid_each_other_the_clock_and_the_title_at_1366x768() {
        let ctx = styled();
        let mut saved = SavedLayout::default();
        for state in &mut saved.panels {
            state.open = true;
        }
        let shared = MenuLayout::new(saved);
        attach(&ctx, shared.clone());
        let (mut playing, mut speed) = (false, 1.0);
        let size = Vec2::new(1366.0, 768.0);
        let mut scene = Rect::NOTHING;
        for _ in 0..4 {
            scene = draw_sized(&ctx, Tab::Atom, size, vec![], &mut playing, &mut speed).1;
        }
        let title = Rect::from_min_size(scene.min + Vec2::new(20.0, 60.0), Vec2::new(300.0, 80.0));
        let clock = time_rect(&ctx).unwrap();
        let floating = [Menu::Preparation, Menu::Interaction].map(|m| menu_rect(&ctx, m));
        assert!(!floating[0].intersects(floating[1]), "{floating:?}");
        for rect in floating {
            assert!(!rect.intersects(clock), "{rect:?} under {clock:?}");
            assert!(!rect.intersects(title), "{rect:?} over {title:?}");
            assert!(scene.contains_rect(rect), "{rect:?} outside {scene:?}");
        }
        assert!([Menu::Preparation, Menu::Interaction].iter().all(|m| {
            shared.snapshot().panels[index(Tab::Atom, *m)]
                .position
                .is_some()
        }));
    }
    #[test]
    fn titles_stay_whole_and_controls_reachable_at_minimum_width() {
        for tab in [Tab::Multiscale, Tab::Atom, Tab::Hadron] {
            let ctx = styled();
            let mut saved = SavedLayout::default();
            for (i, state) in saved.panels.iter_mut().enumerate() {
                state.open = true;
                state.dock = if i % 2 == 0 { Dock::Left } else { Dock::Right };
            }
            saved.columns = [[COLUMN_MIN; 2]; 3];
            attach(&ctx, MenuLayout::new(saved));
            // Worst case: every panel has a ? help button.
            let mut out = None;
            for _ in 0..3 {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            Pos2::ZERO,
                            Vec2::new(1440.0, 1000.0),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        begin(ui, tab);
                        for kind in Menu::ALL.into_iter().filter(|m| available(tab, *m)) {
                            menu_with_help(
                                ui.ctx(),
                                kind,
                                |ui| {
                                    ui.label("Help");
                                },
                                |ui| {
                                    ui.label("Content");
                                },
                            );
                        }
                    },
                );
                output.textures_delta.clear();
                out = Some(output);
            }
            let out = out.unwrap();
            let titles: Vec<_> = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some(t.galley.clone()),
                    _ => None,
                })
                .collect();
            // Camera is a scene-corner block absent from columns.
            let kinds: Vec<Menu> = Menu::ALL
                .into_iter()
                .filter(|m| available(tab, *m) && !matches!(m, Menu::Camera))
                .collect();
            for kind in &kinds {
                let galley = titles
                    .iter()
                    .find(|g| g.text() == kind.title())
                    .unwrap_or_else(|| panic!("{tab:?}: {:?}", kind.title()));
                assert!(!galley.elided, "{tab:?}: {} clipped", kind.title());
                assert!((menu_rect(&ctx, *kind).width() - COLUMN_MIN).abs() < 0.5);
            }
            let count = |needle: &str| titles.iter().filter(|g| g.text() == needle).count();
            assert_eq!(count("×"), kinds.len(), "{tab:?}");
            assert_eq!(count("?"), kinds.len(), "{tab:?}");
            assert_eq!(count("←") + count("→"), kinds.len(), "{tab:?}");
        }
    }
    #[test]
    fn placement_prefers_free_space_and_falls_back_to_hard_obstacles() {
        let area = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(700.0, 500.0));
        let size = Vec2::new(300.0, 200.0);
        let clock = Rect::from_min_size(Pos2::new(200.0, 0.0), Vec2::new(300.0, 40.0));
        let title = Rect::from_min_size(Pos2::new(0.0, 50.0), Vec2::new(300.0, 80.0));
        let first = place(area, size, size.y, &[clock], &[title]);
        let first = Rect::from_min_size(first, size);
        assert!(
            !first.intersects(clock) && !first.intersects(title),
            "{first:?}"
        );
        let second =
            Rect::from_min_size(place(area, size, size.y, &[clock, first], &[title]), size);
        assert!(
            !second.intersects(first) && !second.intersects(title),
            "{second:?}"
        );
        // A tall window shortens to free space below the heading rather than covering it.
        let tall = Vec2::new(300.0, 440.0);
        let third = place(area, tall, 200.0, &[clock, first], &[title]);
        let third = Rect::from_min_max(third, Pos2::new(third.x + tall.x, area.bottom()));
        assert!(third.height() >= 200.0, "{third:?}");
        for obstacle in [clock, first, title] {
            assert!(!third.intersects(obstacle), "{third:?} / {obstacle:?}");
        }
        // If soft obstacles leave no space, still avoid clocks and other windows.
        let fourth = Rect::from_min_size(place(area, size, size.y, &[clock, first], &[area]), size);
        assert!(
            !fourth.intersects(clock) && !fourth.intersects(first),
            "{fourth:?}"
        );
    }
    #[test]
    fn narrow_windows_shrink_both_columns_before_the_scene() {
        assert_eq!(
            column_widths(1440.0, [400.0, 300.0], [true, true]),
            [400.0, 300.0]
        );
        assert_eq!(
            column_widths(1440.0, [400.0, 300.0], [true, false]),
            [400.0, 0.0]
        );
        let [l, r] = column_widths(900.0, [400.0, 400.0], [true, true]);
        assert!((l + r + SCENE_MIN - 900.0).abs() < 0.01 && (l - r).abs() < 0.01);
        assert_eq!(
            column_widths(500.0, [400.0, 400.0], [true, true]),
            [COLUMN_MIN; 2]
        );
        assert_eq!(
            column_widths(1440.0, [9999.0, 1.0], [true, true]),
            [COLUMN_MAX, COLUMN_MIN]
        );
    }
}
