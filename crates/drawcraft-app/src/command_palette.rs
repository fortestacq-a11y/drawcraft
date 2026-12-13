use drawcraft_core::zindex::ZOrderAction;
use eframe::egui::{self, CornerRadius, FontId, Margin, Sense, Stroke};

use crate::icons::{paint_chip_chrome, IconCache, IconId};
use crate::interaction::Tool;
use crate::theme::{
    ThemePalette, BORDER_WIDTH, FONT_BODY, FONT_CAPTION, FONT_HEADING, FONT_KEYCAP, RADIUS_INPUT,
    RADIUS_KEYCAP, RADIUS_PANEL, RADIUS_WIDGET,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteCategory {
    Tools,
    App,
    Selection,
    Export,
}

impl PaletteCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::Tools => "Tools",
            Self::App => "App",
            Self::Selection => "Selection",
            Self::Export => "Export",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteAction {
    SelectTool(Tool),
    InsertImage,
    ToggleToolLock,
    ToggleDarkMode,
    ToggleLibrary,
    ToggleProperties,
    ToggleGrid,
    ToggleSnap,
    ZoomToFit,
    ResetZoom,
    ZoomIn,
    ZoomOut,
    Undo,
    Redo,
    SelectAll,
    Duplicate,
    Group,
    Ungroup,
    ZOrder(ZOrderAction),
    DeleteSelected,
    ClearCanvas,
    OpenShortcutsHelp,
    OpenExportDialog,
    SaveScene,
    OpenScene,
    CopyAsSvg,
    ExportPngQuick,
}

#[derive(Clone, Copy, Debug)]
pub struct PaletteCommand {
    pub id: &'static str,
    pub category: PaletteCategory,
    pub icon: IconId,
    pub label: &'static str,
    pub keywords: &'static str,
    pub shortcut: &'static [&'static str],
    pub action: PaletteAction,
}

pub const PALETTE_COMMANDS: &[PaletteCommand] = &[
    // Tools
    PaletteCommand {
        id: "tool.line",
        category: PaletteCategory::Tools,
        icon: IconId::Line,
        label: "Line",
        keywords: "line segment draw",
        shortcut: &["6"],
        action: PaletteAction::SelectTool(Tool::Line),
    },
    PaletteCommand {
        id: "tool.selection",
        category: PaletteCategory::Tools,
        icon: IconId::Select,
        label: "Selection",
        keywords: "select pointer cursor",
        shortcut: &["S"],
        action: PaletteAction::SelectTool(Tool::Selection),
    },
    PaletteCommand {
        id: "tool.hand",
        category: PaletteCategory::Tools,
        icon: IconId::Hand,
        label: "Hand (pan tool)",
        keywords: "hand pan move scroll",
        shortcut: &["H"],
        action: PaletteAction::SelectTool(Tool::Hand),
    },
    PaletteCommand {
        id: "tool.rect",
        category: PaletteCategory::Tools,
        icon: IconId::Rect,
        label: "Rectangle",
        keywords: "rectangle box square",
        shortcut: &["1"],
        action: PaletteAction::SelectTool(Tool::Rectangle),
    },
    PaletteCommand {
        id: "tool.triangle",
        category: PaletteCategory::Tools,
        icon: IconId::Triangle,
        label: "Triangle",
        keywords: "triangle polygon shape",
        shortcut: &["2"],
        action: PaletteAction::SelectTool(Tool::Triangle),
    },
    PaletteCommand {
        id: "tool.diamond",
        category: PaletteCategory::Tools,
        icon: IconId::Diamond,
        label: "Diamond",
        keywords: "diamond rhombus decision",
        shortcut: &["3"],
        action: PaletteAction::SelectTool(Tool::Diamond),
    },
    PaletteCommand {
        id: "tool.ellipse",
        category: PaletteCategory::Tools,
        icon: IconId::Ellipse,
        label: "Ellipse",
        keywords: "ellipse circle oval",
        shortcut: &["4"],
        action: PaletteAction::SelectTool(Tool::Ellipse),
    },
    PaletteCommand {
        id: "tool.arrow",
        category: PaletteCategory::Tools,
        icon: IconId::Arrow,
        label: "Arrow",
        keywords: "arrow connector",
        shortcut: &["5"],
        action: PaletteAction::SelectTool(Tool::Arrow),
    },
    PaletteCommand {
        id: "tool.draw",
        category: PaletteCategory::Tools,
        icon: IconId::Draw,
        label: "Freedraw",
        keywords: "pencil draw sketch brush",
        shortcut: &["7"],
        action: PaletteAction::SelectTool(Tool::Freedraw),
    },
    PaletteCommand {
        id: "tool.text",
        category: PaletteCategory::Tools,
        icon: IconId::Text,
        label: "Text",
        keywords: "text typography label",
        shortcut: &["8"],
        action: PaletteAction::SelectTool(Tool::Text),
    },
    PaletteCommand {
        id: "tool.image",
        category: PaletteCategory::Tools,
        icon: IconId::Image,
        label: "Insert image",
        keywords: "image photo picture",
        shortcut: &["9"],
        action: PaletteAction::InsertImage,
    },
    PaletteCommand {
        id: "tool.frame",
        category: PaletteCategory::Tools,
        icon: IconId::Frame,
        label: "Frame tool",
        keywords: "frame artboard container",
        shortcut: &["F"],
        action: PaletteAction::SelectTool(Tool::Frame),
    },
    PaletteCommand {
        id: "tool.eraser",
        category: PaletteCategory::Tools,
        icon: IconId::Eraser,
        label: "Eraser",
        keywords: "eraser erase delete",
        shortcut: &["0"],
        action: PaletteAction::SelectTool(Tool::Eraser),
    },
    PaletteCommand {
        id: "tool.laser",
        category: PaletteCategory::Tools,
        icon: IconId::Laser,
        label: "Laser pointer",
        keywords: "laser pointer present",
        shortcut: &["K"],
        action: PaletteAction::SelectTool(Tool::Laser),
    },
    // App
    PaletteCommand {
        id: "app.dark_mode",
        category: PaletteCategory::App,
        icon: IconId::Moon,
        label: "Toggle dark mode",
        keywords: "theme dark light appearance",
        shortcut: &["Shift", "Alt", "D"],
        action: PaletteAction::ToggleDarkMode,
    },
    PaletteCommand {
        id: "app.library",
        category: PaletteCategory::App,
        icon: IconId::Library,
        label: "Toggle library drawer",
        keywords: "library shapes stencils",
        shortcut: &[],
        action: PaletteAction::ToggleLibrary,
    },
    PaletteCommand {
        id: "app.props",
        category: PaletteCategory::App,
        icon: IconId::Menu,
        label: "Toggle properties panel",
        keywords: "properties inspector sidebar",
        shortcut: &[],
        action: PaletteAction::ToggleProperties,
    },
    PaletteCommand {
        id: "app.grid",
        category: PaletteCategory::App,
        icon: IconId::Grid,
        label: "Toggle grid",
        keywords: "grid background show",
        shortcut: &["Ctrl", "'"],
        action: PaletteAction::ToggleGrid,
    },
    PaletteCommand {
        id: "app.snap",
        category: PaletteCategory::App,
        icon: IconId::Magnet,
        label: "Snap to objects",
        keywords: "snap align magnet guides",
        shortcut: &["Alt", "S"],
        action: PaletteAction::ToggleSnap,
    },
    PaletteCommand {
        id: "app.lock_tool",
        category: PaletteCategory::App,
        icon: IconId::Lock,
        label: "Keep selected tool active",
        keywords: "lock tool persistent",
        shortcut: &["Q"],
        action: PaletteAction::ToggleToolLock,
    },
    PaletteCommand {
        id: "app.zoom_fit",
        category: PaletteCategory::App,
        icon: IconId::ZoomReset,
        label: "Zoom to fit scene",
        keywords: "zoom fit center viewport",
        shortcut: &["Shift", "1"],
        action: PaletteAction::ZoomToFit,
    },
    PaletteCommand {
        id: "app.zoom_reset",
        category: PaletteCategory::App,
        icon: IconId::ZoomReset,
        label: "Reset zoom (100%)",
        keywords: "zoom 100 reset",
        shortcut: &["Ctrl", "0"],
        action: PaletteAction::ResetZoom,
    },
    PaletteCommand {
        id: "app.zoom_in",
        category: PaletteCategory::App,
        icon: IconId::ZoomIn,
        label: "Zoom in",
        keywords: "zoom in larger",
        shortcut: &["Ctrl", "+"],
        action: PaletteAction::ZoomIn,
    },
    PaletteCommand {
        id: "app.zoom_out",
        category: PaletteCategory::App,
        icon: IconId::ZoomOut,
        label: "Zoom out",
        keywords: "zoom out smaller",
        shortcut: &["Ctrl", "-"],
        action: PaletteAction::ZoomOut,
    },
    PaletteCommand {
        id: "app.shortcuts",
        category: PaletteCategory::App,
        icon: IconId::Bolt,
        label: "Keyboard shortcuts",
        keywords: "help shortcuts hotkeys keys",
        shortcut: &["?"],
        action: PaletteAction::OpenShortcutsHelp,
    },
    // Selection & History
    PaletteCommand {
        id: "edit.undo",
        category: PaletteCategory::Selection,
        icon: IconId::Undo,
        label: "Undo",
        keywords: "undo history revert",
        shortcut: &["Ctrl", "Z"],
        action: PaletteAction::Undo,
    },
    PaletteCommand {
        id: "edit.redo",
        category: PaletteCategory::Selection,
        icon: IconId::Redo,
        label: "Redo",
        keywords: "redo history forward",
        shortcut: &["Ctrl", "Shift", "Z"],
        action: PaletteAction::Redo,
    },
    PaletteCommand {
        id: "sel.all",
        category: PaletteCategory::Selection,
        icon: IconId::Select,
        label: "Select all elements",
        keywords: "select all everything",
        shortcut: &["Ctrl", "A"],
        action: PaletteAction::SelectAll,
    },
    PaletteCommand {
        id: "sel.dup",
        category: PaletteCategory::Selection,
        icon: IconId::Duplicate,
        label: "Duplicate selection",
        keywords: "duplicate copy clone",
        shortcut: &["Ctrl", "D"],
        action: PaletteAction::Duplicate,
    },
    PaletteCommand {
        id: "sel.group",
        category: PaletteCategory::Selection,
        icon: IconId::Group,
        label: "Group selection",
        keywords: "group elements combine",
        shortcut: &["Ctrl", "G"],
        action: PaletteAction::Group,
    },
    PaletteCommand {
        id: "sel.ungroup",
        category: PaletteCategory::Selection,
        icon: IconId::Ungroup,
        label: "Ungroup selection",
        keywords: "ungroup split elements",
        shortcut: &["Ctrl", "Shift", "G"],
        action: PaletteAction::Ungroup,
    },
    PaletteCommand {
        id: "sel.front",
        category: PaletteCategory::Selection,
        icon: IconId::BringToFront,
        label: "Bring to front",
        keywords: "zindex order front layer",
        shortcut: &["Ctrl", "Shift", "]"],
        action: PaletteAction::ZOrder(ZOrderAction::BringToFront),
    },
    PaletteCommand {
        id: "sel.forward",
        category: PaletteCategory::Selection,
        icon: IconId::BringForward,
        label: "Bring forward",
        keywords: "zindex order forward layer",
        shortcut: &["Ctrl", "]"],
        action: PaletteAction::ZOrder(ZOrderAction::BringForward),
    },
    PaletteCommand {
        id: "sel.backward",
        category: PaletteCategory::Selection,
        icon: IconId::SendBackward,
        label: "Send backward",
        keywords: "zindex order backward layer",
        shortcut: &["Ctrl", "["],
        action: PaletteAction::ZOrder(ZOrderAction::SendBackward),
    },
    PaletteCommand {
        id: "sel.back",
        category: PaletteCategory::Selection,
        icon: IconId::SendToBack,
        label: "Send to back",
        keywords: "zindex order back layer",
        shortcut: &["Ctrl", "Shift", "["],
        action: PaletteAction::ZOrder(ZOrderAction::SendToBack),
    },
    PaletteCommand {
        id: "sel.delete",
        category: PaletteCategory::Selection,
        icon: IconId::Trash,
        label: "Delete selected",
        keywords: "delete remove trash",
        shortcut: &["Del"],
        action: PaletteAction::DeleteSelected,
    },
    PaletteCommand {
        id: "sel.clear",
        category: PaletteCategory::Selection,
        icon: IconId::Trash,
        label: "Clear canvas",
        keywords: "clear reset empty canvas",
        shortcut: &[],
        action: PaletteAction::ClearCanvas,
    },
    // Export
    PaletteCommand {
        id: "export.image",
        category: PaletteCategory::Export,
        icon: IconId::ExportImage,
        label: "Export image...",
        keywords: "export png svg modal dialog",
        shortcut: &["Ctrl", "Shift", "E"],
        action: PaletteAction::OpenExportDialog,
    },
    PaletteCommand {
        id: "export.save",
        category: PaletteCategory::Export,
        icon: IconId::Download,
        label: "Save to disk (.drawcraft)",
        keywords: "save file scene disk drawcraft",
        shortcut: &["Ctrl", "S"],
        action: PaletteAction::SaveScene,
    },
    PaletteCommand {
        id: "export.open",
        category: PaletteCategory::Export,
        icon: IconId::LoadFolder,
        label: "Open scene...",
        keywords: "open load file drawcraft excalidraw",
        shortcut: &["Ctrl", "O"],
        action: PaletteAction::OpenScene,
    },
    PaletteCommand {
        id: "export.png_file",
        category: PaletteCategory::Export,
        icon: IconId::PngFile,
        label: "Save scene as PNG...",
        keywords: "png image export raster",
        shortcut: &[],
        action: PaletteAction::ExportPngQuick,
    },
    PaletteCommand {
        id: "export.copy_svg",
        category: PaletteCategory::Export,
        icon: IconId::SvgFile,
        label: "Copy scene as SVG",
        keywords: "copy clipboard svg vector",
        shortcut: &[],
        action: PaletteAction::CopyAsSvg,
    },
];

pub struct CommandPaletteState {
    pub open: bool,
    pub query: String,
    pub selected_idx: usize,
    pub recently_used: Vec<&'static str>,
    just_opened: bool,
}

impl Default for CommandPaletteState {
    fn default() -> Self {
        Self {
            open: false,
            query: String::new(),
            selected_idx: 0,
            recently_used: vec!["tool.line"],
            just_opened: false,
        }
    }
}

pub struct PaletteDisplayGroup {
    pub title: &'static str,
    pub show_history_icon: bool,
    pub items: Vec<&'static PaletteCommand>,
}

impl CommandPaletteState {
    pub fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open_palette();
        }
    }

    pub fn open_palette(&mut self) {
        self.open = true;
        self.query.clear();
        self.selected_idx = 0;
        self.just_opened = true;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.query.clear();
        self.just_opened = false;
    }

    pub fn record_recent(&mut self, id: &'static str) {
        self.recently_used.retain(|&x| x != id);
        self.recently_used.insert(0, id);
        if self.recently_used.len() > 5 {
            self.recently_used.truncate(5);
        }
    }

    pub fn filtered_groups(&self) -> Vec<PaletteDisplayGroup> {
        let q = self.query.trim().to_ascii_lowercase();
        if q.is_empty() {
            let mut groups = Vec::new();
            let recent_cmds: Vec<&'static PaletteCommand> = self
                .recently_used
                .iter()
                .filter_map(|&id| PALETTE_COMMANDS.iter().find(|c| c.id == id))
                .collect();
            if !recent_cmds.is_empty() {
                groups.push(PaletteDisplayGroup {
                    title: "Recently used",
                    show_history_icon: true,
                    items: recent_cmds,
                });
            }
            for cat in [
                PaletteCategory::App,
                PaletteCategory::Export,
                PaletteCategory::Tools,
                PaletteCategory::Selection,
            ] {
                let items: Vec<_> = PALETTE_COMMANDS
                    .iter()
                    .filter(|c| c.category == cat)
                    .collect();
                if !items.is_empty() {
                    groups.push(PaletteDisplayGroup {
                        title: cat.label(),
                        show_history_icon: false,
                        items,
                    });
                }
            }
            groups
        } else {
            let mut groups = Vec::new();
            for cat in [
                PaletteCategory::Tools,
                PaletteCategory::App,
                PaletteCategory::Selection,
                PaletteCategory::Export,
            ] {
                let items: Vec<_> = PALETTE_COMMANDS
                    .iter()
                    .filter(|c| c.category == cat && matches_query(c, &q))
                    .collect();
                if !items.is_empty() {
                    groups.push(PaletteDisplayGroup {
                        title: cat.label(),
                        show_history_icon: false,
                        items,
                    });
                }
            }
            groups
        }
    }

    pub fn flat_items(&self) -> Vec<&'static PaletteCommand> {
        self.filtered_groups()
            .into_iter()
            .flat_map(|g| g.items)
            .collect()
    }

    pub fn move_selection(&mut self, delta: isize) {
        let len = self.flat_items().len();
        if len == 0 {
            self.selected_idx = 0;
            return;
        }
        let next = (self.selected_idx as isize + delta).rem_euclid(len as isize);
        self.selected_idx = next as usize;
    }
}

fn matches_query(cmd: &PaletteCommand, q: &str) -> bool {
    let hay_label = cmd.label.to_ascii_lowercase();
    let hay_kw = cmd.keywords.to_ascii_lowercase();
    let hay_cat = cmd.category.label().to_ascii_lowercase();
    let hay_sc = cmd.shortcut.join(" ").to_ascii_lowercase();
    q.split_whitespace().all(|word| {
        hay_label.contains(word)
            || hay_kw.contains(word)
            || hay_cat.contains(word)
            || hay_sc.contains(word)
    })
}

fn draw_keycap_pill(ui: &mut egui::Ui, t: &ThemePalette, text: &str) {
    t.keycap_frame().show(ui, |ui| {
        ui.label(egui::RichText::new(text).size(FONT_KEYCAP).color(t.text));
    });
}

fn draw_arrow_keycaps(ui: &mut egui::Ui, icons: &mut IconCache, t: &ThemePalette) {
    t.keycap_frame().show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for icon in [IconId::ArrowUp, IconId::ArrowDown] {
                let (r, _) = ui.allocate_exact_size(egui::vec2(11.0, 13.0), Sense::hover());
                icons.draw(ui, icon, r.center(), 11.0, t.text);
            }
        });
    });
}

/// Renders the Ctrl+/ Command Palette modal and returns an action if the user selected one.
pub fn render_command_palette(
    ctx: &egui::Context,
    state: &mut CommandPaletteState,
    icons: &mut IconCache,
    t: &ThemePalette,
) -> Option<PaletteAction> {
    if !state.open {
        return None;
    }

    let screen = ctx.content_rect();
    let mut executed: Option<(&'static str, PaletteAction)> = None;

    // Handle Up/Down/Enter/Escape while open
    let (up, down, enter, esc) = ctx.input(|i| {
        (
            i.key_pressed(egui::Key::ArrowUp),
            i.key_pressed(egui::Key::ArrowDown),
            i.key_pressed(egui::Key::Enter),
            i.key_pressed(egui::Key::Escape),
        )
    });
    if esc {
        state.close();
        return None;
    }
    if up {
        state.move_selection(-1);
    }
    if down {
        state.move_selection(1);
    }

    let flat_count = state.flat_items().len();
    if flat_count == 0 {
        state.selected_idx = 0;
    } else if state.selected_idx >= flat_count {
        state.selected_idx = flat_count - 1;
    }

    if enter {
        if let Some(cmd) = state.flat_items().get(state.selected_idx).copied() {
            state.record_recent(cmd.id);
            state.close();
            return Some(cmd.action);
        }
    }

    // Dimmed backdrop covering canvas + chrome; click outside closes palette
    let mut clicked_outside = false;
    egui::Area::new(egui::Id::unique("command_palette_backdrop"))
        .fixed_pos(screen.min)
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, t.backdrop);
            if resp.clicked() {
                clicked_outside = true;
            }
        });
    if clicked_outside {
        state.close();
        return None;
    }

    let modal_w = (screen.width() - 48.0).clamp(340.0, 600.0);
    let modal_max_h = (screen.height() - 120.0).clamp(320.0, 660.0);

    egui::Area::new(egui::Id::unique("command_palette_modal"))
        .anchor(egui::Align2::CENTER_TOP, [0.0, 64.0])
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            t.island_frame(RADIUS_PANEL, Margin::same(18))
                .show(ui, |ui| {
                    ui.set_width(modal_w - 36.0);

                    // Search Box: thin soft grey border + subtle focus ring
                    let search_id = ui.scope_id().with("command_palette_search_input");
                    let search_focused =
                        state.just_opened || ui.ctx().memory(|m| m.has_focus(search_id));
                    let search_resp = t
                        .search_input_frame(Margin::symmetric(12, 9), search_focused)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (icon_rect, _) =
                                    ui.allocate_exact_size(egui::vec2(18.0, 18.0), Sense::hover());
                                icons.draw(ui, IconId::Search, icon_rect.center(), 16.0, t.muted);
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut state.query)
                                        .id(search_id)
                                        .desired_width(ui.available_width())
                                        .frame(egui::Frame::NONE)
                                        .font(FontId::proportional(FONT_HEADING))
                                        .hint_text(
                                            egui::RichText::new(
                                                "Search menus, commands, and discover hidden gems",
                                            )
                                            .color(t.muted),
                                        ),
                                );
                                if state.just_opened {
                                    resp.request_focus();
                                    state.just_opened = false;
                                }
                                if resp.changed() {
                                    state.selected_idx = 0;
                                }
                            });
                        });
                    if search_focused {
                        t.paint_focus_ring(ui.painter(), search_resp.response.rect, RADIUS_INPUT);
                    }

                    ui.add_space(6.0);
                    // Keycap Hints Bar (real arrow icons + Enter label + Esc)
                    ui.horizontal(|ui| {
                        let est_w = 248.0;
                        let pad = ((ui.available_width() - est_w) * 0.5).max(0.0);
                        ui.add_space(pad);
                        draw_arrow_keycaps(ui, icons, t);
                        ui.label(
                            egui::RichText::new("Select")
                                .size(FONT_CAPTION)
                                .color(t.muted),
                        );
                        ui.add_space(8.0);
                        draw_keycap_pill(ui, t, "Enter");
                        ui.label(
                            egui::RichText::new("Confirm")
                                .size(FONT_CAPTION)
                                .color(t.muted),
                        );
                        ui.add_space(8.0);
                        draw_keycap_pill(ui, t, "Esc");
                        ui.label(
                            egui::RichText::new("Close")
                                .size(FONT_CAPTION)
                                .color(t.muted),
                        );
                    });

                    ui.add_space(8.0);
                    let groups = state.filtered_groups();
                    let list_h = (modal_max_h - 110.0).max(180.0);
                    egui::ScrollArea::vertical()
                        .max_height(list_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if groups.is_empty() {
                                ui.add_space(24.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        egui::RichText::new("No matching commands")
                                            .size(FONT_BODY)
                                            .color(t.muted),
                                    );
                                });
                                return;
                            }

                            let mut flat_idx = 0usize;
                            for (gi, group) in groups.into_iter().enumerate() {
                                if gi > 0 {
                                    ui.add_space(6.0);
                                }
                                ui.horizontal(|ui| {
                                    ui.add_space(4.0);
                                    ui.label(
                                        egui::RichText::new(group.title)
                                            .size(FONT_BODY)
                                            .strong()
                                            .color(t.muted),
                                    );
                                    if group.show_history_icon {
                                        let (r, _) = ui.allocate_exact_size(
                                            egui::vec2(16.0, 16.0),
                                            Sense::hover(),
                                        );
                                        icons.draw(
                                            ui,
                                            IconId::HistoryCommand,
                                            r.center(),
                                            14.5,
                                            t.muted,
                                        );
                                    }
                                });
                                ui.add_space(2.0);

                                for cmd in group.items {
                                    let row_idx = flat_idx;
                                    flat_idx += 1;
                                    let is_selected = row_idx == state.selected_idx;

                                    let desired = egui::vec2(ui.available_width(), 34.0);
                                    let (rect, resp) =
                                        ui.allocate_exact_size(desired, Sense::click());
                                    if resp.hovered() {
                                        state.selected_idx = row_idx;
                                    }
                                    let fg = paint_chip_chrome(
                                        ui,
                                        rect,
                                        &resp,
                                        t,
                                        RADIUS_WIDGET,
                                        is_selected,
                                        false,
                                        true,
                                    );
                                    if (up || down) && is_selected {
                                        resp.scroll_to_me(Some(egui::Align::Center));
                                    }

                                    let icon_center =
                                        egui::pos2(rect.left() + 18.0, rect.center().y);
                                    icons.draw(ui, cmd.icon, icon_center, 16.0, fg);

                                    ui.painter().text(
                                        egui::pos2(rect.left() + 36.0, rect.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        cmd.label,
                                        FontId::proportional(FONT_HEADING),
                                        fg,
                                    );

                                    // Shortcut pills right-aligned inside row
                                    if !cmd.shortcut.is_empty() {
                                        let mut x_cursor = rect.right() - 8.0;
                                        for &k in cmd.shortcut.iter().rev() {
                                            let galley = ui.painter().layout_no_wrap(
                                                k.to_string(),
                                                FontId::proportional(FONT_KEYCAP),
                                                t.text,
                                            );
                                            let pill_w = galley.size().x + 12.0;
                                            let pill_h = 20.0;
                                            let pill_rect = egui::Rect::from_min_size(
                                                egui::pos2(
                                                    x_cursor - pill_w,
                                                    rect.center().y - pill_h * 0.5,
                                                ),
                                                egui::vec2(pill_w, pill_h),
                                            );
                                            ui.painter().rect_filled(
                                                pill_rect,
                                                CornerRadius::same(RADIUS_KEYCAP),
                                                t.btn_bg,
                                            );
                                            ui.painter().rect_stroke(
                                                pill_rect,
                                                CornerRadius::same(RADIUS_KEYCAP),
                                                Stroke::new(BORDER_WIDTH, t.border),
                                                egui::StrokeKind::Inside,
                                            );
                                            ui.painter().galley(
                                                egui::pos2(
                                                    pill_rect.center().x - galley.size().x * 0.5,
                                                    pill_rect.center().y - galley.size().y * 0.5,
                                                ),
                                                galley,
                                                t.text,
                                            );
                                            x_cursor -= pill_w + 4.0;
                                        }
                                    }

                                    if resp.clicked() {
                                        executed = Some((cmd.id, cmd.action));
                                    }
                                }
                            }
                        });
                });
        });

    if let Some((id, act)) = executed {
        state.record_recent(id);
        state.close();
        Some(act)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_palette_search_and_recent_ordering() {
        let mut st = CommandPaletteState::default();
        assert!(!st.open);
        let initial_groups = st.filtered_groups();
        assert_eq!(initial_groups[0].title, "Recently used");
        assert_eq!(initial_groups[0].items[0].id, "tool.line");

        st.query = "png".to_string();
        let flat = st.flat_items();
        assert!(!flat.is_empty());
        assert!(flat.iter().any(|c| c.id == "export.png_file"));

        st.query.clear();
        st.record_recent("app.dark_mode");
        let after = st.filtered_groups();
        assert_eq!(after[0].items[0].id, "app.dark_mode");
        assert_eq!(after[0].items[1].id, "tool.line");
    }

    #[test]
    fn command_palette_navigation_wraps() {
        let mut st = CommandPaletteState::default();
        let total = st.flat_items().len();
        assert!(total > 10);
        st.move_selection(-1);
        assert_eq!(st.selected_idx, total - 1);
        st.move_selection(1);
        assert_eq!(st.selected_idx, 0);
    }
}
