use std::collections::HashMap;

use eframe::egui;
use excalidraw_core::zindex::ZOrderAction;
use excalidraw_core::{
    get_common_bounds, get_frame_like_title, is_transparent, FillStyle, Scene, StrokeStyle,
    DEFAULT_CANVAS_BACKGROUND_PICKS, DEFAULT_ELEMENT_BACKGROUND_PICKS,
    DEFAULT_ELEMENT_STROKE_PICKS, FONT_FAMILY_CASCADIA, FONT_FAMILY_COMIC_SHANNS,
    FONT_FAMILY_EXCALIFONT, FONT_FAMILY_HELVETICA, FONT_FAMILY_LILITA_ONE, FONT_FAMILY_NUNITO,
    FONT_FAMILY_VIRGIL, FULL_COLOR_FAMILIES,
};
use excalidraw_render::color::parse_hex_color;
use excalidraw_render::{InteractiveOverlay, Renderer};

use crate::interaction::{EditorController, Tool};

pub struct LibraryUiAction {
    pub open_library: bool,
    pub save_library: bool,
    pub add_selection: bool,
    pub insert_id: Option<String>,
    pub delete_id: Option<String>,
}

fn hex_to_color32(hex: &str) -> egui::Color32 {
    if is_transparent(hex) {
        return egui::Color32::TRANSPARENT;
    }
    if let Some(c) = parse_hex_color(hex) {
        let u = c.to_color_u8();
        egui::Color32::from_rgba_unmultiplied(u.red(), u.green(), u.blue(), u.alpha())
    } else {
        egui::Color32::BLACK
    }
}

fn color_swatch_button(ui: &mut egui::Ui, hex: &str, selected: bool) -> egui::Response {
    let size = egui::vec2(20.0, 20.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let painter = ui.painter();
    if is_transparent(hex) {
        painter.rect_filled(rect, 3.0, egui::Color32::from_gray(238));
        painter.line_segment(
            [rect.left_bottom(), rect.right_top()],
            egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(200, 60, 60)),
        );
    } else {
        painter.rect_filled(rect, 3.0, hex_to_color32(hex));
    }
    let border = if selected {
        egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(0x69, 0x65, 0xdb))
    } else {
        egui::Stroke::new(1.0_f32, egui::Color32::from_gray(140))
    };
    painter.rect_stroke(rect, 3.0, border, egui::StrokeKind::Inside);
    resp.on_hover_text(hex)
}

fn color_picker_row(
    ui: &mut egui::Ui,
    id_salt: &str,
    picks: &[&str],
    current: &str,
    allow_transparent: bool,
    palette_open: &mut bool,
    on_pick: &mut dyn FnMut(&str),
) {
    ui.horizontal(|ui| {
        for &hex in picks {
            let active = hex.eq_ignore_ascii_case(current);
            if color_swatch_button(ui, hex, active).clicked() {
                on_pick(hex);
            }
        }
        if ui
            .push_id(id_salt, |ui| ui.selectable_label(*palette_open, "..."))
            .inner
            .clicked()
        {
            *palette_open = !*palette_open;
        }
    });
    if *palette_open {
        egui::Frame::group(ui.style())
            .inner_margin(egui::Margin::same(4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if allow_transparent
                        && color_swatch_button(ui, "transparent", is_transparent(current)).clicked()
                    {
                        on_pick("transparent");
                    }
                    if color_swatch_button(ui, "#ffffff", current.eq_ignore_ascii_case("#ffffff"))
                        .clicked()
                    {
                        on_pick("#ffffff");
                    }
                    if color_swatch_button(ui, "#1e1e1e", current.eq_ignore_ascii_case("#1e1e1e"))
                        .clicked()
                    {
                        on_pick("#1e1e1e");
                    }
                });
                egui::ScrollArea::vertical()
                    .max_height(150.0)
                    .id_salt(format!("{id_salt}_scroll"))
                    .show(ui, |ui| {
                        for (name, shades) in FULL_COLOR_FAMILIES {
                            ui.horizontal(|ui| {
                                for hex in shades {
                                    let active = hex.eq_ignore_ascii_case(current);
                                    if color_swatch_button(ui, hex, active).clicked() {
                                        on_pick(hex);
                                    }
                                }
                                ui.small(name);
                            });
                        }
                    });
            });
    }
}

pub fn render_properties_panel(
    ctx: &egui::Context,
    ctrl: &mut EditorController,
    stroke_palette_open: &mut bool,
    bg_palette_open: &mut bool,
) {
    let sel_snapshot: Vec<excalidraw_core::Element> = ctrl
        .scene
        .selected_elements()
        .into_iter()
        .cloned()
        .collect();
    let has_sel = !sel_snapshot.is_empty();
    let first = sel_snapshot.first();

    let eff_stroke = first
        .map(|e| e.stroke_color.clone())
        .unwrap_or_else(|| ctrl.current_stroke_color.clone());
    let eff_bg = first
        .map(|e| e.background_color.clone())
        .unwrap_or_else(|| ctrl.current_background_color.clone());
    let eff_fill = first.map(|e| e.fill_style).unwrap_or(ctrl.current_fill_style);
    let eff_sw = first
        .map(|e| e.stroke_width)
        .unwrap_or(ctrl.current_stroke_width);
    let eff_ss = first
        .map(|e| e.stroke_style)
        .unwrap_or(ctrl.current_stroke_style);
    let eff_rough = first.map(|e| e.roughness).unwrap_or(ctrl.current_roughness);
    let eff_opacity = first.map(|e| e.opacity).unwrap_or(ctrl.current_opacity);
    let eff_rounded = first
        .map(|e| e.roundness.is_some())
        .unwrap_or(!ctrl.current_roundness_sharp);

    let show_text = ctrl.active_tool == Tool::Text
        || sel_snapshot.iter().any(|e| {
            e.is_text()
                || e.bound_elements
                    .as_ref()
                    .is_some_and(|b| b.iter().any(|be| be.kind == "text"))
        });
    let eff_ff = sel_snapshot
        .iter()
        .find_map(|e| {
            if e.is_text() {
                e.font_family
            } else {
                excalidraw_core::get_bound_text_element(e, &ctrl.scene.elements)
                    .and_then(|bt| bt.font_family)
            }
        })
        .unwrap_or(ctrl.current_font_family);
    let eff_fs = sel_snapshot
        .iter()
        .find_map(|e| {
            if e.is_text() {
                e.font_size
            } else {
                excalidraw_core::get_bound_text_element(e, &ctrl.scene.elements)
                    .and_then(|bt| bt.font_size)
            }
        })
        .unwrap_or(ctrl.current_font_size);
    let eff_align = sel_snapshot
        .iter()
        .find_map(|e| {
            if e.is_text() {
                e.text_align.clone()
            } else {
                excalidraw_core::get_bound_text_element(e, &ctrl.scene.elements)
                    .and_then(|bt| bt.text_align.clone())
            }
        })
        .unwrap_or_else(|| ctrl.current_text_align.clone());

    let selected_frame = if sel_snapshot.len() == 1 && sel_snapshot[0].is_frame_like() {
        Some(sel_snapshot[0].clone())
    } else {
        None
    };

    egui::Area::new(egui::Id::new("properties_panel"))
        .anchor(egui::Align2::LEFT_TOP, [12.0, 62.0])
        .show(ctx, |ui| {
            egui::Frame::window(ui.style())
                .corner_radius(10.0)
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(214.0);
                    egui::ScrollArea::vertical()
                        .max_height(640.0)
                        .show(ui, |ui| {
                            if let Some(frame) = &selected_frame {
                                ui.strong("Frame");
                                let mut name_buf = get_frame_like_title(frame).to_string();
                                if ui.text_edit_singleline(&mut name_buf).changed() {
                                    ctrl.set_selected_frame_name(&name_buf);
                                }
                                if ui.button("Remove children from frame").clicked() {
                                    ctrl.remove_all_children_from_selected_frame();
                                }
                                ui.separator();
                            }

                            ui.small("Canvas background");
                            ui.horizontal(|ui| {
                                for &hex in &DEFAULT_CANVAS_BACKGROUND_PICKS {
                                    let active = ctrl.scene.view_background_color.eq_ignore_ascii_case(hex);
                                    if color_swatch_button(ui, hex, active).clicked() {
                                        ctrl.scene.view_background_color = hex.to_string();
                                        ctrl.scene.bump_static_revision();
                                    }
                                }
                            });
                            ui.separator();

                            ui.small("Stroke");
                            color_picker_row(
                                ui,
                                "stroke_picker",
                                &DEFAULT_ELEMENT_STROKE_PICKS,
                                &eff_stroke,
                                false,
                                stroke_palette_open,
                                &mut |hex| ctrl.update_selected_stroke_color(hex),
                            );

                            ui.small("Background");
                            color_picker_row(
                                ui,
                                "bg_picker",
                                &DEFAULT_ELEMENT_BACKGROUND_PICKS,
                                &eff_bg,
                                true,
                                bg_palette_open,
                                &mut |hex| ctrl.update_selected_background_color(hex),
                            );

                            ui.small("Fill");
                            ui.horizontal(|ui| {
                                for (fill, lbl) in [
                                    (FillStyle::Hachure, "Hachure"),
                                    (FillStyle::CrossHatch, "Cross"),
                                    (FillStyle::Solid, "Solid"),
                                ] {
                                    if ui.selectable_label(eff_fill == fill, lbl).clicked() {
                                        ctrl.update_selected_fill_style(fill);
                                    }
                                }
                            });

                            ui.small("Stroke width");
                            ui.horizontal(|ui| {
                                for (w, lbl) in [(1.0, "Thin"), (2.0, "Bold"), (4.0, "Extra")] {
                                    if ui.selectable_label((eff_sw - w).abs() < 0.1, lbl).clicked() {
                                        ctrl.update_selected_stroke_width(w);
                                    }
                                }
                            });

                            ui.small("Stroke style");
                            ui.horizontal(|ui| {
                                for (s, lbl) in [
                                    (StrokeStyle::Solid, "Solid"),
                                    (StrokeStyle::Dashed, "Dashed"),
                                    (StrokeStyle::Dotted, "Dotted"),
                                ] {
                                    if ui.selectable_label(eff_ss == s, lbl).clicked() {
                                        ctrl.update_selected_stroke_style(s);
                                    }
                                }
                            });

                            ui.small("Sloppiness");
                            ui.horizontal(|ui| {
                                for (r, lbl) in [(0, "Arch"), (1, "Artist"), (2, "Cartoon")] {
                                    if ui.selectable_label(eff_rough == r, lbl).clicked() {
                                        ctrl.update_selected_roughness(r);
                                    }
                                }
                            });

                            ui.small("Edges");
                            ui.horizontal(|ui| {
                                if ui.selectable_label(!eff_rounded, "Sharp").clicked() {
                                    ctrl.update_selected_roundness(false);
                                }
                                if ui.selectable_label(eff_rounded, "Round").clicked() {
                                    ctrl.update_selected_roundness(true);
                                }
                            });

                            ui.small("Opacity");
                            let mut op = eff_opacity as i32;
                            if ui.add(egui::Slider::new(&mut op, 0..=100)).changed() {
                                ctrl.update_selected_opacity(op as i64);
                            }

                            if show_text {
                                ui.separator();
                                ui.small("Font family");
                                ui.horizontal_wrapped(|ui| {
                                    for (ff, lbl) in [
                                        (FONT_FAMILY_EXCALIFONT, "Excalifont"),
                                        (FONT_FAMILY_NUNITO, "Nunito"),
                                        (FONT_FAMILY_LILITA_ONE, "Lilita"),
                                        (FONT_FAMILY_COMIC_SHANNS, "Comic"),
                                        (FONT_FAMILY_VIRGIL, "Virgil"),
                                        (FONT_FAMILY_HELVETICA, "Helvetica"),
                                        (FONT_FAMILY_CASCADIA, "Code"),
                                    ] {
                                        if ui.selectable_label(eff_ff == ff, lbl).clicked() {
                                            ctrl.update_selected_font_family(ff);
                                        }
                                    }
                                });
                                ui.small("Font size");
                                ui.horizontal(|ui| {
                                    for (sz, lbl) in [(16.0, "S"), (20.0, "M"), (28.0, "L"), (36.0, "XL")] {
                                        if ui.selectable_label((eff_fs - sz).abs() < 0.5, lbl).clicked() {
                                            ctrl.update_selected_font_size(sz);
                                        }
                                    }
                                });
                                ui.small("Text align");
                                ui.horizontal(|ui| {
                                    for align in ["left", "center", "right"] {
                                        if ui.selectable_label(eff_align == align, align).clicked() {
                                            ctrl.update_selected_text_align(align);
                                        }
                                    }
                                });
                            }

                            if has_sel {
                                ui.separator();
                                ui.small("Layers");
                                ui.horizontal(|ui| {
                                    if ui.button("<<").on_hover_text("Send to back").clicked() {
                                        ctrl.zindex_action(ZOrderAction::SendToBack);
                                    }
                                    if ui.button("<").on_hover_text("Send backward").clicked() {
                                        ctrl.zindex_action(ZOrderAction::SendBackward);
                                    }
                                    if ui.button(">").on_hover_text("Bring forward").clicked() {
                                        ctrl.zindex_action(ZOrderAction::BringForward);
                                    }
                                    if ui.button(">>").on_hover_text("Bring to front").clicked() {
                                        ctrl.zindex_action(ZOrderAction::BringToFront);
                                    }
                                });
                                ui.horizontal(|ui| {
                                    let locked = sel_snapshot.iter().all(|e| e.locked);
                                    if ui.selectable_label(locked, if locked { "Unlock" } else { "Lock" }).clicked() {
                                        ctrl.toggle_selected_locked();
                                    }
                                    if ui.button("Dup").clicked() {
                                        ctrl.duplicate_selected(10.0, 10.0);
                                    }
                                    if ui.button("Del").clicked() {
                                        ctrl.delete_selected();
                                    }
                                });
                                if ui.button("+ Add selection to library").clicked() {
                                    if let Err(err) = ctrl.add_selection_to_library() {
                                        ctrl.status_message = Some(err);
                                    }
                                }
                            }
                        });
                });
        });
}

pub fn render_library_panel(
    ctx: &egui::Context,
    ctrl: &EditorController,
    thumb_cache: &mut HashMap<(String, bool), egui::TextureHandle>,
) -> LibraryUiAction {
    let mut act = LibraryUiAction {
        open_library: false,
        save_library: false,
        add_selection: false,
        insert_id: None,
        delete_id: None,
    };

    egui::Area::new(egui::Id::new("library_panel"))
        .anchor(egui::Align2::RIGHT_TOP, [-12.0, 62.0])
        .show(ctx, |ui| {
            egui::Frame::window(ui.style())
                .corner_radius(10.0)
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(248.0);
                    ui.horizontal(|ui| {
                        ui.strong("Library");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Save...").clicked() {
                                act.save_library = true;
                            }
                            if ui.button("Open...").clicked() {
                                act.open_library = true;
                            }
                        });
                    });
                    if ui
                        .add_enabled(
                            !ctrl.scene.selected_element_ids.is_empty(),
                            egui::Button::new("+ Add selection to library"),
                        )
                        .clicked()
                    {
                        act.add_selection = true;
                    }
                    ui.separator();

                    if ctrl.library_items.is_empty() {
                        ui.weak("No library items yet.\nLoad a .excalidrawlib file or add a selection.");
                    } else {
                        egui::ScrollArea::vertical()
                            .max_height(520.0)
                            .show(ui, |ui| {
                                for item in &ctrl.library_items {
                                    let key = (item.id.clone(), ctrl.scene.dark_mode);
                                    let tex = thumb_cache.entry(key).or_insert_with(|| {
                                        render_library_thumbnail(ctx, &item.elements, ctrl.scene.dark_mode, &item.id)
                                    });
                                    egui::Frame::group(ui.style())
                                        .inner_margin(egui::Margin::same(6))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                let img_btn = ui.add(
                                                    egui::Button::image(egui::Image::new((tex.id(), egui::vec2(72.0, 56.0))))
                                                        .frame(true),
                                                );
                                                if img_btn.clicked() {
                                                    act.insert_id = Some(item.id.clone());
                                                }
                                                ui.vertical(|ui| {
                                                    let title = item
                                                        .name
                                                        .as_deref()
                                                        .unwrap_or("Library item");
                                                    ui.strong(title);
                                                    ui.small(format!("{} element(s)", item.elements.len()));
                                                    ui.horizontal(|ui| {
                                                        if ui.button("Insert").clicked() {
                                                            act.insert_id = Some(item.id.clone());
                                                        }
                                                        if ui.button("x").on_hover_text("Remove").clicked() {
                                                            act.delete_id = Some(item.id.clone());
                                                        }
                                                    });
                                                });
                                            });
                                        });
                                }
                            });
                    }
                });
        });

    act
}

fn render_library_thumbnail(
    ctx: &egui::Context,
    elements: &[excalidraw_core::Element],
    dark_mode: bool,
    item_id: &str,
) -> egui::TextureHandle {
    let mut mini = Scene::new();
    mini.elements = elements.to_vec();
    mini.dark_mode = dark_mode;
    if let Some(bounds) = get_common_bounds(mini.elements.iter()) {
        mini.camera.zoom_to_rect(bounds, 144.0, 112.0);
    }
    let mut renderer = Renderer::new();
    let image = if let Some(pm) =
        renderer.render(&mini, &InteractiveOverlay::default(), 144.0, 112.0, 1.0)
    {
        egui::ColorImage::from_rgba_unmultiplied([pm.width() as usize, pm.height() as usize], pm.data())
    } else {
        egui::ColorImage::new([1, 1], egui::Color32::TRANSPARENT)
    };
    ctx.load_texture(
        format!("lib_thumb_{item_id}_{dark_mode}"),
        image,
        egui::TextureOptions::LINEAR,
    )
}
