use std::collections::HashMap;

use drawcraft_rough::path_data::{absolutize, normalize, parse_path};
use eframe::egui::{self, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Rect as SkRect,
    Stroke as SkStroke, Transform,
};

use crate::theme::{ThemePalette, CHIP_CORNER_RADIUS};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IconId {
    Menu,
    Grid,
    Magnet,
    Lock,
    Unlock,
    Hand,
    Select,
    Rect,
    Triangle,
    Diamond,
    Ellipse,
    Arrow,
    Line,
    Draw,
    Text,
    Image,
    Frame,
    Eraser,
    Laser,
    ExportImage,
    Moon,
    Sun,
    Library,
    Hachure,
    FillBackslash,
    CrossHatch,
    FillHorizontal,
    FillVertical,
    SolidFill,
    StrokeSolid,
    StrokeDashed,
    StrokeDotted,
    SloppinessArch,
    SloppinessArtist,
    SloppinessComic,
    EdgeSharp,
    EdgeRound,
    SendToBack,
    SendBackward,
    BringForward,
    BringToFront,
    Duplicate,
    Group,
    Ungroup,
    Trash,
    ZoomOut,
    ZoomIn,
    ZoomReset,
    Undo,
    Redo,
    Help,
    LoadFolder,
    SaveFloppy,
    Download,
    Check,
    Search,
    HistoryCommand,
    Bolt,
    PngFile,
    SvgFile,
    Eyedropper,
    ArrowUp,
    ArrowDown,
    ArrowSharp,
    ArrowCurved,
    ArrowElbow,
    HeadNone,
    HeadArrowStart,
    HeadArrowEnd,
    HeadTriangleStart,
    HeadTriangleEnd,
    HeadBarStart,
    HeadBarEnd,
    HeadCircleStart,
    HeadCircleEnd,
    HeadDiamondStart,
    HeadDiamondEnd,
}

#[allow(dead_code)]
pub const ALL_ICONS: &[IconId] = &[
    IconId::Menu,
    IconId::Grid,
    IconId::Magnet,
    IconId::Lock,
    IconId::Unlock,
    IconId::Hand,
    IconId::Select,
    IconId::Rect,
    IconId::Triangle,
    IconId::Diamond,
    IconId::Ellipse,
    IconId::Arrow,
    IconId::Line,
    IconId::Draw,
    IconId::Text,
    IconId::Image,
    IconId::Frame,
    IconId::Eraser,
    IconId::Laser,
    IconId::ExportImage,
    IconId::Moon,
    IconId::Sun,
    IconId::Library,
    IconId::Hachure,
    IconId::FillBackslash,
    IconId::CrossHatch,
    IconId::FillHorizontal,
    IconId::FillVertical,
    IconId::SolidFill,
    IconId::StrokeSolid,
    IconId::StrokeDashed,
    IconId::StrokeDotted,
    IconId::SloppinessArch,
    IconId::SloppinessArtist,
    IconId::SloppinessComic,
    IconId::EdgeSharp,
    IconId::EdgeRound,
    IconId::SendToBack,
    IconId::SendBackward,
    IconId::BringForward,
    IconId::BringToFront,
    IconId::Duplicate,
    IconId::Group,
    IconId::Ungroup,
    IconId::Trash,
    IconId::ZoomOut,
    IconId::ZoomIn,
    IconId::ZoomReset,
    IconId::Undo,
    IconId::Redo,
    IconId::Help,
    IconId::LoadFolder,
    IconId::SaveFloppy,
    IconId::Download,
    IconId::Check,
    IconId::Search,
    IconId::HistoryCommand,
    IconId::Bolt,
    IconId::PngFile,
    IconId::SvgFile,
    IconId::Eyedropper,
    IconId::ArrowUp,
    IconId::ArrowDown,
    IconId::ArrowSharp,
    IconId::ArrowCurved,
    IconId::ArrowElbow,
    IconId::HeadNone,
    IconId::HeadArrowStart,
    IconId::HeadArrowEnd,
    IconId::HeadTriangleStart,
    IconId::HeadTriangleEnd,
    IconId::HeadBarStart,
    IconId::HeadBarEnd,
    IconId::HeadCircleStart,
    IconId::HeadCircleEnd,
    IconId::HeadDiamondStart,
    IconId::HeadDiamondEnd,
];

struct PathLayer {
    d: &'static str,
    fill: bool,
    stroke: bool,
    weight_override: Option<f32>,
}

impl PathLayer {
    const fn stroke_only(d: &'static str) -> Self {
        Self {
            d,
            fill: false,
            stroke: true,
            weight_override: None,
        }
    }

    const fn stroke_weighted(d: &'static str, w: f32) -> Self {
        Self {
            d,
            fill: false,
            stroke: true,
            weight_override: Some(w),
        }
    }

    const fn filled_and_stroked(d: &'static str) -> Self {
        Self {
            d,
            fill: true,
            stroke: true,
            weight_override: None,
        }
    }
}

struct IconDef {
    view_box: f32,
    rotate_deg: f32,
    default_weight: f32,
    paths: &'static [PathLayer],
    clip_rect: Option<(f32, f32, f32, f32, f32)>,
    clip_paths: &'static [&'static str],
    extra_rects: &'static [(f32, f32, f32, f32)],
}

const fn icon_def(id: IconId) -> IconDef {
    use IconId::*;
    match id {
        Menu => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.7,
                    paths: &[PathLayer::stroke_only("M4 6H20 M4 12H20 M4 18H20")],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        Grid => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.5,
                    paths: &[PathLayer::stroke_only(
                        "M3 6H21 M3 12H21 M3 18H21 M6 3V21 M12 3V21 M18 3V21",
                    )],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        Magnet => {
            const {
                IconDef {
            view_box: 24.0,
            rotate_deg: 0.0,
            default_weight: 1.5,
            paths: &[PathLayer::stroke_only(
                "M4 13v-8a2 2 0 0 1 2 -2h1a2 2 0 0 1 2 2v8a2 2 0 0 0 6 0v-8a2 2 0 0 1 2 -2h1a2 2 0 0 1 2 2v8a8 8 0 0 1 -16 0 M4 8H9 M15 8H19",
            )],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        Lock => {
            const {
                IconDef {
            view_box: 20.0,
            rotate_deg: 0.0,
            default_weight: 1.4,
            paths: &[
                PathLayer::stroke_only("M13.542 8.542H6.458a2.5 2.5 0 0 0-2.5 2.5v3.75a2.5 2.5 0 0 0 2.5 2.5h7.084a2.5 2.5 0 0 0 2.5-2.5v-3.75a2.5 2.5 0 0 0-2.5-2.5Z"),
                PathLayer::stroke_only("M10 13.958a1.042 1.042 0 1 0 0-2.083 1.042 1.042 0 0 0 0 2.083Z"),
                PathLayer::stroke_only("M6.667 8.333V5.417C6.667 3.806 8.159 2.5 10 2.5c1.841 0 3.333 1.306 3.333 2.917v2.916"),
            ],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        Unlock => {
            const {
                IconDef {
            view_box: 20.0,
            rotate_deg: 0.0,
            default_weight: 1.4,
            paths: &[
                PathLayer::stroke_only("M13.542 8.542H6.458a2.5 2.5 0 0 0-2.5 2.5v3.75a2.5 2.5 0 0 0 2.5 2.5h7.084a2.5 2.5 0 0 0 2.5-2.5v-3.75a2.5 2.5 0 0 0-2.5-2.5Z"),
                PathLayer::stroke_only("M10 13.958a1.042 1.042 0 1 0 0-2.083 1.042 1.042 0 0 0 0 2.083Z"),
                PathLayer::stroke_only("M6.667 8.333V5.175C6.667 3.55 8.159 2.25 10 2.25c1.73 0 3.15 1.15 3.31 2.65"),
            ],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        Hand => {
            const {
                IconDef {
            view_box: 24.0,
            rotate_deg: 0.0,
            default_weight: 1.45,
            paths: &[
                PathLayer::stroke_only("M8 13v-7.5a1.5 1.5 0 0 1 3 0v6.5"),
                PathLayer::stroke_only("M11 5.5v-2a1.5 1.5 0 1 1 3 0v8.5"),
                PathLayer::stroke_only("M14 5.5a1.5 1.5 0 0 1 3 0v6.5"),
                PathLayer::stroke_only("M17 7.5a1.5 1.5 0 0 1 3 0v8.5a6 6 0 0 1 -6 6h-2h.208a6 6 0 0 1 -5.012 -2.7a69.74 69.74 0 0 1 -.196 -.3c-.312 -.479 -1.407 -2.388 -3.286 -5.728a1.5 1.5 0 0 1 .536 -2.022a1.867 1.867 0 0 1 2.28 .28l1.47 1.47"),
            ],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        Select => {
            const {
                IconDef {
            view_box: 22.0,
            rotate_deg: 0.0,
            default_weight: 1.45,
            paths: &[
                PathLayer::stroke_only("M6 6l4.153 11.793a0.365 .365 0 0 0 .331 .207a0.366 .366 0 0 0 .332 -.207l2.184 -4.793l4.787 -1.994a0.355 .355 0 0 0 .213 -.323a0.355 .355 0 0 0 -.213 -.323l-11.787 -4.36z"),
                PathLayer::stroke_only("M13.5 13.5l4.5 4.5"),
            ],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        Rect => {
            const {
                IconDef {
            view_box: 24.0,
            rotate_deg: 0.0,
            default_weight: 1.6,
            paths: &[PathLayer::stroke_only("M6 4H18A2 2 0 0 1 20 6V18A2 2 0 0 1 18 20H6A2 2 0 0 1 4 18V6A2 2 0 0 1 6 4Z")],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        Triangle => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.6,
                    paths: &[PathLayer::stroke_only("M12 4L20 19H4Z")],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        Diamond => {
            const {
                IconDef {
            view_box: 24.0,
            rotate_deg: 0.0,
            default_weight: 1.6,
            paths: &[PathLayer::stroke_only("M10.5 20.4l-6.9 -6.9c-.781 -.781 -.781 -2.219 0 -3l6.9 -6.9c.781 -.781 2.219 -.781 3 0l6.9 6.9c.781 .781 .781 2.219 0 3l-6.9 6.9c-.781 .781 -2.219 .781 -3 0z")],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        Ellipse => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.6,
                    paths: &[PathLayer::stroke_only(
                        "M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0",
                    )],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        Arrow => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.65,
                    paths: &[PathLayer::stroke_only("M5 12H19 M15 16L19 12L15 8")],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        Line => {
            const {
                IconDef {
                    view_box: 20.0,
                    rotate_deg: 0.0,
                    default_weight: 1.55,
                    paths: &[PathLayer::stroke_only("M4.167 10H15.833")],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        Draw => {
            const {
                IconDef {
            view_box: 20.0,
            rotate_deg: 0.0,
            default_weight: 1.35,
            paths: &[
                PathLayer::stroke_only("m7.643 15.69 7.774-7.773a2.357 2.357 0 1 0-3.334-3.334L4.31 12.357a3.333 3.333 0 0 0-.977 2.357v1.953h1.953c.884 0 1.732-.352 2.357-.977Z"),
                PathLayer::stroke_only("m11.25 5.417 3.333 3.333"),
            ],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        Text => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.55,
                    paths: &[PathLayer::stroke_only(
                        "M4 20H7 M14 20H21 M6.9 15H13.8 M10.2 6.3L16 20 M5 20L11 4H13L20 20",
                    )],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        Image => {
            const {
                IconDef {
            view_box: 20.0,
            rotate_deg: 0.0,
            default_weight: 1.35,
            paths: &[
                PathLayer::stroke_weighted("M12.5 6.667h.01", 1.8),
                PathLayer::stroke_only("M4.91 2.625h10.18a2.284 2.284 0 0 1 2.285 2.284v10.182a2.284 2.284 0 0 1-2.284 2.284H4.909a2.284 2.284 0 0 1-2.284-2.284V4.909a2.284 2.284 0 0 1 2.284-2.284Z"),
                PathLayer::stroke_only("m3.333 12.5 3.334-3.333c.773-.745 1.726-.745 2.5 0l4.166 4.166"),
                PathLayer::stroke_only("m11.667 11.667.833-.834c.774-.744 1.726-.744 2.5 0l1.667 1.667"),
            ],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        Frame => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.55,
                    paths: &[PathLayer::stroke_only("M4 7H20 M4 17H20 M7 4V20 M17 4V20")],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        Eraser => {
            const {
                IconDef {
            view_box: 24.0,
            rotate_deg: 0.0,
            default_weight: 1.55,
            paths: &[
                PathLayer::stroke_only("M19 20h-10.5l-4.21 -4.3a1 1 0 0 1 0 -1.41l10 -10a1 1 0 0 1 1.41 0l5 5a1 1 0 0 1 0 1.41l-9.2 9.3"),
                PathLayer::stroke_only("M18 13.3l-6.3 -6.3"),
            ],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        Laser => {
            const {
                IconDef {
            view_box: 20.0,
            rotate_deg: 90.0,
            default_weight: 1.3,
            paths: &[
                PathLayer::stroke_only("m9.644 13.69 7.774-7.773a2.357 2.357 0 0 0-3.334-3.334l-7.773 7.774L8 12l1.643 1.69Z"),
                PathLayer::stroke_only("m13.25 3.417 3.333 3.333M10 10l2-2M5 15l3-3M2.156 17.894l1-1M5.453 19.029l-.144-1.407M2.377 11.887l.866 1.118M8.354 17.273l-1.194-.758M.953 14.652l1.408.13"),
            ],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        ExportImage => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.55,
                    paths: &[
                        PathLayer::stroke_weighted("M15 8h.01", 1.9),
                        PathLayer::stroke_only(
                            "M12 20h-5a3 3 0 0 1 -3 -3v-10a3 3 0 0 1 3 -3h10a3 3 0 0 1 3 3v5",
                        ),
                        PathLayer::stroke_only("M4 15l4 -4c.928 -.893 2.072 -.893 3 0l4 4"),
                        PathLayer::stroke_only("M14 14l1 -1c.617 -.593 1.328 -.793 2.009 -.598"),
                        PathLayer::stroke_only("M19 16v6 M22 19l-3 3l-3 -3"),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        Moon => {
            const {
                IconDef {
                    view_box: 20.0,
                    rotate_deg: 0.0,
                    default_weight: 1.4,
                    paths: &[PathLayer::stroke_only(
                        "M10 2.5h.328a6.25 6.25 0 0 0 6.6 10.372A7.5 7.5 0 1 1 10 2.493V2.5Z",
                    )],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        Sun => {
            const {
                IconDef {
            view_box: 20.0,
            rotate_deg: 0.0,
            default_weight: 1.45,
            paths: &[PathLayer::stroke_only("M10 12.5a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5ZM10 4.167V2.5M14.167 5.833l1.166-1.166M15.833 10H17.5M14.167 14.167l1.166 1.166M10 15.833V17.5M5.833 14.167l-1.166 1.166M5 10H3.333M5.833 5.833 4.667 4.667")],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        Library => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.45,
                    paths: &[
                        PathLayer::stroke_only("M3 19a9 9 0 0 1 9 0a9 9 0 0 1 9 0"),
                        PathLayer::stroke_only("M3 6a9 9 0 0 1 9 0a9 9 0 0 1 9 0"),
                        PathLayer::stroke_only("M3 6V19 M12 6V19 M21 6V19"),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        Hachure => {
            const {
                IconDef {
            view_box: 20.0,
            rotate_deg: 0.0,
            default_weight: 1.25,
            paths: &[PathLayer::stroke_only("M5.879 2.625h8.242a3.254 3.254 0 0 1 3.254 3.254v8.242a3.254 3.254 0 0 1-3.254 3.254H5.88a3.254 3.254 0 0 1-3.254-3.254V5.88a3.254 3.254 0 0 1 3.254-3.254Z")],
            clip_rect: Some((2.625, 2.625, 14.75, 14.75, 3.254)),
            clip_paths: &["M2.258 15.156 15.156 2.258M7.324 20.222 20.222 7.325m-20.444 5.35L12.675-.222m-8.157 18.34L17.416 5.22"],
            extra_rects: &[],
        }
            }
        }
        FillBackslash => {
            const {
                IconDef {
            view_box: 20.0,
            rotate_deg: 0.0,
            default_weight: 1.25,
            paths: &[PathLayer::stroke_only("M5.879 2.625h8.242a3.254 3.254 0 0 1 3.254 3.254v8.242a3.254 3.254 0 0 1-3.254 3.254H5.88a3.254 3.254 0 0 1-3.254-3.254V5.88a3.254 3.254 0 0 1 3.254-3.254Z")],
            clip_rect: Some((2.625, 2.625, 14.75, 14.75, 3.254)),
            clip_paths: &["M2.258 4.844 15.156 17.742M7.324-.222 20.222 12.675M-.222 7.325 12.675 20.222M4.518 1.88 17.416 14.78"],
            extra_rects: &[],
        }
            }
        }
        CrossHatch => {
            const {
                IconDef {
            view_box: 20.0,
            rotate_deg: 0.0,
            default_weight: 1.25,
            paths: &[PathLayer::stroke_only("M5.879 2.625h8.242a3.254 3.254 0 0 1 3.254 3.254v8.242a3.254 3.254 0 0 1-3.254 3.254H5.88a3.254 3.254 0 0 1-3.254-3.254V5.88a3.254 3.254 0 0 1 3.254-3.254Z")],
            clip_rect: Some((2.625, 2.625, 14.75, 14.75, 3.254)),
            clip_paths: &["M2.426 15.044 15.044 2.426M7.383 20 20 7.383M0 12.617 12.617 0m-7.98 17.941L17.256 5.324m-2.211 12.25L2.426 4.956M20 12.617 7.383 0m5.234 20L0 7.383m17.941 7.98L5.324 2.745"],
            extra_rects: &[],
        }
            }
        }
        FillHorizontal => {
            const {
                IconDef {
            view_box: 20.0,
            rotate_deg: 0.0,
            default_weight: 1.25,
            paths: &[PathLayer::stroke_only("M5.879 2.625h8.242a3.254 3.254 0 0 1 3.254 3.254v8.242a3.254 3.254 0 0 1-3.254 3.254H5.88a3.254 3.254 0 0 1-3.254-3.254V5.88a3.254 3.254 0 0 1 3.254-3.254Z")],
            clip_rect: Some((2.625, 2.625, 14.75, 14.75, 3.254)),
            clip_paths: &["M1.5 6.5 H18.5 M1.5 10 H18.5 M1.5 13.5 H18.5"],
            extra_rects: &[],
        }
            }
        }
        FillVertical => {
            const {
                IconDef {
            view_box: 20.0,
            rotate_deg: 0.0,
            default_weight: 1.25,
            paths: &[PathLayer::stroke_only("M5.879 2.625h8.242a3.254 3.254 0 0 1 3.254 3.254v8.242a3.254 3.254 0 0 1-3.254 3.254H5.88a3.254 3.254 0 0 1-3.254-3.254V5.88a3.254 3.254 0 0 1 3.254-3.254Z")],
            clip_rect: Some((2.625, 2.625, 14.75, 14.75, 3.254)),
            clip_paths: &["M6.5 1.5 V18.5 M10 1.5 V18.5 M13.5 1.5 V18.5"],
            extra_rects: &[],
        }
            }
        }
        SolidFill => {
            const {
                IconDef {
            view_box: 20.0,
            rotate_deg: 0.0,
            default_weight: 1.25,
            paths: &[PathLayer::filled_and_stroked("M4.91 2.625h10.18a2.284 2.284 0 0 1 2.285 2.284v10.182a2.284 2.284 0 0 1-2.284 2.284H4.909a2.284 2.284 0 0 1-2.284-2.284V4.909a2.284 2.284 0 0 1 2.284-2.284Z")],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        StrokeSolid => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.85,
                    paths: &[PathLayer::stroke_only("M4 12H20")],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        StrokeDashed => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 2.0,
                    paths: &[PathLayer::stroke_only("M5 12H7 M11 12H13 M17 12H19")],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        StrokeDotted => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 2.2,
                    paths: &[PathLayer::stroke_only(
                        "M4 12v.01 M8 12v.01 M12 12v.01 M16 12v.01 M20 12v.01",
                    )],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        SloppinessArch => {
            const {
                IconDef {
            view_box: 20.0,
            rotate_deg: 0.0,
            default_weight: 1.35,
            paths: &[PathLayer::stroke_only("M2.5 12.038c1.655-.885 5.9-3.292 8.568-4.354 2.668-1.063.101 2.821 1.32 3.104 1.218.283 5.112-1.814 5.112-1.814")],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        SloppinessArtist => {
            const {
                IconDef {
            view_box: 20.0,
            rotate_deg: 0.0,
            default_weight: 1.35,
            paths: &[PathLayer::stroke_only("M2.5 12.563c1.655-.886 5.9-3.293 8.568-4.355 2.668-1.062.101 2.822 1.32 3.105 1.218.283 5.112-1.814 5.112-1.814m-13.469 2.23c2.963-1.586 6.13-5.62 7.468-4.998 1.338.623-1.153 4.11-.132 5.595 1.02 1.487 6.133-1.43 6.133-1.43")],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        SloppinessComic => {
            const {
                IconDef {
            view_box: 20.0,
            rotate_deg: 0.0,
            default_weight: 1.35,
            paths: &[PathLayer::stroke_only("M2.5 11.936c1.737-.879 8.627-5.346 10.42-5.268 1.795.078-.418 5.138.345 5.736.763.598 3.53-1.789 4.235-2.147M2.929 9.788c1.164-.519 5.47-3.28 6.987-3.114 1.519.165 1 3.827 2.121 4.109 1.122.281 3.839-2.016 4.606-2.42")],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        EdgeSharp => {
            const {
                IconDef {
            view_box: 20.0,
            rotate_deg: 0.0,
            default_weight: 1.5,
            paths: &[
                PathLayer::stroke_only("M3.333 10V6.667C3.333 6.043 3.334 4.933 3.335 3.336C4.952 3.334 6.063 3.333 6.667 3.333H10"),
                PathLayer::stroke_only("M13.333 3.333V3.343 M16.667 3.333V3.343 M16.667 6.667V6.677 M16.667 10V10.01 M3.333 13.333V13.343 M16.667 13.333V13.343 M3.333 16.667V16.677 M6.667 16.667V16.677 M10 16.667V16.677 M13.333 16.667V16.677 M16.667 16.667V16.677"),
            ],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        EdgeRound => {
            const {
                IconDef {
            view_box: 24.0,
            rotate_deg: 0.0,
            default_weight: 1.6,
            paths: &[
                PathLayer::stroke_only("M4 12v-4a4 4 0 0 1 4 -4h4"),
                PathLayer::stroke_only("M16 4V4.01 M20 4V4.01 M20 8V8.01 M20 12V12.01 M4 16V16.01 M20 16V16.01 M4 20V20.01 M8 20V20.01 M12 20V20.01 M16 20V20.01 M20 20V20.01"),
            ],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        SendToBack => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 180.0,
                    default_weight: 1.65,
                    paths: &[PathLayer::stroke_only(
                        "M12 10l0 10 M12 10l4 4 M12 10l-4 4 M4 4l16 0",
                    )],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        SendBackward => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 180.0,
                    default_weight: 1.65,
                    paths: &[PathLayer::stroke_only("M12 5l0 14 M16 9l-4 -4 M8 9l4 -4")],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        BringForward => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.65,
                    paths: &[PathLayer::stroke_only("M12 5l0 14 M16 9l-4 -4 M8 9l4 -4")],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        BringToFront => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.65,
                    paths: &[PathLayer::stroke_only(
                        "M12 10l0 10 M12 10l4 4 M12 10l-4 4 M4 4l16 0",
                    )],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        Duplicate => {
            const {
                IconDef {
            view_box: 20.0,
            rotate_deg: 0.0,
            default_weight: 1.4,
            paths: &[
                PathLayer::stroke_only("M14.375 6.458H8.958a2.5 2.5 0 0 0-2.5 2.5v5.417a2.5 2.5 0 0 0 2.5 2.5h5.417a2.5 2.5 0 0 0 2.5-2.5V8.958a2.5 2.5 0 0 0-2.5-2.5Z"),
                PathLayer::stroke_only("M13.542 6.458V5a1.875 1.875 0 0 0-1.875-1.875H5A1.875 1.875 0 0 0 3.125 5v6.667A1.875 1.875 0 0 0 5 13.542h1.458"),
            ],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        Group => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.45,
                    paths: &[
                        PathLayer::stroke_only("M4 4h11v11h-11z"),
                        PathLayer::stroke_only("M11 11h9v9h-9z"),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[
                        (2.4, 2.4, 3.2, 3.2),
                        (18.4, 2.4, 3.2, 3.2),
                        (2.4, 18.4, 3.2, 3.2),
                        (18.4, 18.4, 3.2, 3.2),
                    ],
                }
            }
        }
        Ungroup => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.45,
                    paths: &[
                        PathLayer::stroke_only("M4 4h11v11h-11z"),
                        PathLayer::stroke_only("M11 11h9v9h-9z"),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[
                        (2.4, 2.4, 3.0, 3.0),
                        (13.5, 2.4, 3.0, 3.0),
                        (2.4, 13.5, 3.0, 3.0),
                        (9.5, 9.5, 3.0, 3.0),
                        (18.5, 9.5, 3.0, 3.0),
                        (9.5, 18.5, 3.0, 3.0),
                        (18.5, 18.5, 3.0, 3.0),
                    ],
                }
            }
        }
        Trash => {
            const {
                IconDef {
            view_box: 20.0,
            rotate_deg: 0.0,
            default_weight: 1.35,
            paths: &[PathLayer::stroke_only(
                "M3.333 5.833h13.334M8.333 9.167v5M11.667 9.167v5M4.167 5.833l.833 10c0 .92.746 1.667 1.667 1.667h6.666c.92 0 1.667-.746 1.667-1.667l.833-10M7.5 5.833v-2.5c0-.46.373-.833.833-.833h3.334c.46 0 .833.373.833.833v2.5",
            )],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        ZoomOut => {
            const {
                IconDef {
                    view_box: 20.0,
                    rotate_deg: 0.0,
                    default_weight: 1.5,
                    paths: &[PathLayer::stroke_only("M5 10H15")],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        ZoomIn => {
            const {
                IconDef {
                    view_box: 20.0,
                    rotate_deg: 0.0,
                    default_weight: 1.5,
                    paths: &[PathLayer::stroke_only("M10 4.167V15.833M4.167 10H15.833")],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        ZoomReset => {
            const {
                IconDef {
            view_box: 24.0,
            rotate_deg: 0.0,
            default_weight: 1.55,
            paths: &[
                PathLayer::stroke_only("M21 21l-6 -6"),
                PathLayer::stroke_only("M3.268 12.043a7.017 7.017 0 0 0 6.634 4.957a7.012 7.012 0 0 0 7.043 -6.131a7 7 0 0 0 -5.314 -7.672a7.021 7.021 0 0 0 -8.241 4.403"),
                PathLayer::stroke_only("M3 4v4h4"),
            ],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        Undo => {
            const {
                IconDef {
            view_box: 20.0,
            rotate_deg: 0.0,
            default_weight: 1.45,
            paths: &[PathLayer::stroke_only("M7.5 10.833 4.167 7.5 7.5 4.167M4.167 7.5h9.166a3.333 3.333 0 0 1 0 6.667H12.5")],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        Redo => {
            const {
                IconDef {
            view_box: 20.0,
            rotate_deg: 0.0,
            default_weight: 1.45,
            paths: &[PathLayer::stroke_only("M12.5 10.833 15.833 7.5 12.5 4.167M15.833 7.5H6.667a3.333 3.333 0 1 0 0 6.667H7.5")],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        Help => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.55,
                    paths: &[
                        PathLayer::stroke_only("M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0"),
                        PathLayer::stroke_weighted("M12 17v.01", 1.9),
                        PathLayer::stroke_only("M12 13.5a1.5 1.5 0 0 1 1 -1.5a2.6 2.6 0 1 0 -3 -4"),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        LoadFolder => {
            const {
                IconDef {
            view_box: 20.0,
            rotate_deg: 0.0,
            default_weight: 1.35,
            paths: &[PathLayer::stroke_only(
                "m9.257 6.351.183.183H15.819c.34 0 .727.182 1.051.506.323.323.505.708.505 1.05v5.819c0 .316-.183.7-.52 1.035-.337.338-.723.522-1.037.522H4.182c-.352 0-.74-.181-1.058-.5-.318-.318-.499-.705-.499-1.057V5.182c0-.351.181-.736.5-1.054.32-.321.71-.503 1.057-.503H6.53l2.726 2.726Z",
            )],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        SaveFloppy => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.5,
                    paths: &[
                        PathLayer::stroke_only(
                            "M6 4h10l4 4v10a2 2 0 0 1 -2 2h-12a2 2 0 0 1 -2 -2v-12a2 2 0 0 1 2 -2",
                        ),
                        PathLayer::stroke_only("M12 14m-2 0a2 2 0 1 0 4 0a2 2 0 1 0 -4 0"),
                        PathLayer::stroke_only("M14 4l0 4l-6 0l0 -4"),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        Download => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.6,
                    paths: &[
                        PathLayer::stroke_only("M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2 -2v-2"),
                        PathLayer::stroke_only("M7 11l5 5l5 -5 M12 4V16"),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        Check => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 2.3,
                    paths: &[PathLayer::stroke_only("M5 12l5 5l10 -10")],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        Search => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.55,
                    paths: &[
                        PathLayer::stroke_only("M10 10m-7 0a7 7 0 1 0 14 0a7 7 0 1 0 -14 0"),
                        PathLayer::stroke_only("M21 21l-6 -6"),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        HistoryCommand => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.55,
                    paths: &[
                        PathLayer::stroke_only("M20.984 12.53a9 9 0 1 0 -7.552 8.355"),
                        PathLayer::stroke_only("M12 7v5l3 3"),
                        PathLayer::stroke_only("M19 16l-2 3h4l-2 3"),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        Bolt => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.45,
                    paths: &[PathLayer::stroke_only(
                        "M13 3l0 7l6 0l-8 11l0 -7l-6 0l8 -11",
                    )],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        Eyedropper => {
            const {
                IconDef {
            view_box: 24.0,
            rotate_deg: 0.0,
            default_weight: 1.65,
            paths: &[
                PathLayer::stroke_only("M11 7l6 6"),
                PathLayer::stroke_only("M4 16l11.7 -11.7a1 1 0 0 1 1.4 0l2.6 2.6a1 1 0 0 1 0 1.4l-11.7 11.7h-4v-4z"),
            ],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
        ArrowUp => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.8,
                    paths: &[PathLayer::stroke_only("M12 5V19 M6 11L12 5L18 11")],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        ArrowDown => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.8,
                    paths: &[PathLayer::stroke_only("M12 5V19 M6 13L12 19L18 13")],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        ArrowSharp => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.75,
                    paths: &[
                        PathLayer::stroke_only("M4 18L11 11L13 13L20 6"),
                        PathLayer::stroke_only("M14.5 6H20V11.5"),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        ArrowCurved => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.75,
                    paths: &[
                        PathLayer::stroke_only("M4 18C7 8 15 16 19.5 6.5"),
                        PathLayer::stroke_only("M14.5 6.5H19.5V11.5"),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        ArrowElbow => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.75,
                    paths: &[
                        PathLayer::stroke_only("M4 17H11.5V7H19.5"),
                        PathLayer::stroke_only("M15.5 3.5L19.5 7L15.5 10.5"),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        HeadNone => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.8,
                    paths: &[PathLayer::stroke_only("M4 12H20")],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        HeadArrowStart => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.8,
                    paths: &[
                        PathLayer::stroke_only("M5 12H20"),
                        PathLayer::stroke_only("M11 7L5 12L11 17"),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        HeadArrowEnd => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.8,
                    paths: &[
                        PathLayer::stroke_only("M4 12H19"),
                        PathLayer::stroke_only("M13 7L19 12L13 17"),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        HeadTriangleStart => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.7,
                    paths: &[
                        PathLayer::stroke_only("M11 12H20"),
                        PathLayer::filled_and_stroked("M5 12L12 7.5V16.5Z"),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        HeadTriangleEnd => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.7,
                    paths: &[
                        PathLayer::stroke_only("M4 12H13"),
                        PathLayer::filled_and_stroked("M19 12L12 7.5V16.5Z"),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        HeadBarStart => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.8,
                    paths: &[
                        PathLayer::stroke_only("M6.5 6.5V17.5"),
                        PathLayer::stroke_only("M6.5 12H20"),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        HeadBarEnd => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.8,
                    paths: &[
                        PathLayer::stroke_only("M4 12H17.5"),
                        PathLayer::stroke_only("M17.5 6.5V17.5"),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        HeadCircleStart => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.7,
                    paths: &[
                        PathLayer::stroke_only("M11.5 12H20"),
                        PathLayer::filled_and_stroked(
                            "M8 8.5A3.5 3.5 0 1 0 8 15.5A3.5 3.5 0 1 0 8 8.5Z",
                        ),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        HeadCircleEnd => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.7,
                    paths: &[
                        PathLayer::stroke_only("M4 12H12.5"),
                        PathLayer::filled_and_stroked(
                            "M16 8.5A3.5 3.5 0 1 0 16 15.5A3.5 3.5 0 1 0 16 8.5Z",
                        ),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        HeadDiamondStart => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.7,
                    paths: &[
                        PathLayer::stroke_only("M13 12H20"),
                        PathLayer::filled_and_stroked("M4.5 12L8.75 8L13 12L8.75 16Z"),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        HeadDiamondEnd => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.7,
                    paths: &[
                        PathLayer::stroke_only("M4 12H11"),
                        PathLayer::filled_and_stroked("M19.5 12L15.25 8L11 12L15.25 16Z"),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        PngFile => {
            const {
                IconDef {
                    view_box: 24.0,
                    rotate_deg: 0.0,
                    default_weight: 1.45,
                    paths: &[
                        PathLayer::stroke_only("M14 3v4a1 1 0 0 0 1 1h4"),
                        PathLayer::stroke_only("M5 12v-7a2 2 0 0 1 2 -2h7l5 5v4"),
                        PathLayer::stroke_only("M20 15h-1a2 2 0 0 0 -2 2v2a2 2 0 0 0 2 2h1v-3"),
                        PathLayer::stroke_only("M5 18h1.5a1.5 1.5 0 0 0 0 -3h-1.5v6"),
                        PathLayer::stroke_only("M11 21v-6l3 6v-6"),
                    ],
                    clip_rect: None,
                    clip_paths: &[],
                    extra_rects: &[],
                }
            }
        }
        SvgFile => {
            const {
                IconDef {
            view_box: 24.0,
            rotate_deg: 0.0,
            default_weight: 1.45,
            paths: &[
                PathLayer::stroke_only("M14 3v4a1 1 0 0 0 1 1h4"),
                PathLayer::stroke_only("M5 12v-7a2 2 0 0 1 2 -2h7l5 5v4"),
                PathLayer::stroke_only("M4 20.25c0 .414 .336 .75 .75 .75h1.25a1 1 0 0 0 1 -1v-1a1 1 0 0 0 -1 -1h-1a1 1 0 0 1 -1 -1v-1a1 1 0 0 1 1 -1h1.25a.75 .75 0 0 1 .75 .75"),
                PathLayer::stroke_only("M10 15l2 6l2 -6"),
                PathLayer::stroke_only("M20 15h-1a2 2 0 0 0 -2 2v2a2 2 0 0 0 2 2h1v-3"),
            ],
            clip_rect: None,
            clip_paths: &[],
            extra_rects: &[],
        }
            }
        }
    }
}

fn build_skia_path(d: &str) -> Option<Path> {
    let segs = normalize(&absolutize(&parse_path(d)));
    let mut pb = PathBuilder::new();
    for seg in segs {
        match seg.key {
            'M' if seg.data.len() >= 2 => pb.move_to(seg.data[0] as f32, seg.data[1] as f32),
            'L' if seg.data.len() >= 2 => pb.line_to(seg.data[0] as f32, seg.data[1] as f32),
            'C' if seg.data.len() >= 6 => pb.cubic_to(
                seg.data[0] as f32,
                seg.data[1] as f32,
                seg.data[2] as f32,
                seg.data[3] as f32,
                seg.data[4] as f32,
                seg.data[5] as f32,
            ),
            'Z' => pb.close(),
            _ => {}
        }
    }
    pb.finish()
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w * 0.5).min(h * 0.5);
    let k = r * 0.552_284_8;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

pub fn rasterize_icon(id: IconId, color: Color32, px_size: u32) -> egui::ColorImage {
    let px = px_size.max(8);
    let def = icon_def(id);
    let Some(mut pixmap) = Pixmap::new(px, px) else {
        return egui::ColorImage::filled([px as usize, px as usize], egui::Color32::TRANSPARENT);
    };
    let scale = px as f32 / def.view_box;
    let half = def.view_box * 0.5;
    let xf = if def.rotate_deg != 0.0 {
        Transform::from_translate(-half, -half)
            .post_rotate(def.rotate_deg)
            .post_translate(half, half)
            .post_scale(scale, scale)
    } else {
        Transform::from_scale(scale, scale)
    };

    let [r, g, b, a] = color.to_array();
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(r, g, b, a));
    paint.anti_alias = true;

    if let Some((cx, cy, cw, ch, cr)) = def.clip_rect {
        if let Some(clip_path) = rounded_rect_path(cx, cy, cw, ch, cr) {
            if let Some(mut mask) = Mask::new(px, px) {
                mask.fill_path(&clip_path, FillRule::Winding, true, xf);
                for &cp in def.clip_paths {
                    if let Some(path) = build_skia_path(cp) {
                        let sk_stroke = SkStroke {
                            width: def.default_weight,
                            line_cap: LineCap::Round,
                            line_join: LineJoin::Round,
                            ..Default::default()
                        };
                        pixmap.stroke_path(&path, &paint, &sk_stroke, xf, Some(&mask));
                    }
                }
            }
        }
    }

    for layer in def.paths {
        if let Some(path) = build_skia_path(layer.d) {
            if layer.fill {
                pixmap.fill_path(&path, &paint, FillRule::EvenOdd, xf, None);
            }
            if layer.stroke {
                let sk_stroke = SkStroke {
                    width: layer.weight_override.unwrap_or(def.default_weight),
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Default::default()
                };
                pixmap.stroke_path(&path, &paint, &sk_stroke, xf, None);
            }
        }
    }

    for &(rx, ry, rw, rh) in def.extra_rects {
        if let Some(rrect) = SkRect::from_xywh(rx, ry, rw, rh) {
            let path = PathBuilder::from_rect(rrect);
            let mut bg_paint = Paint::default();
            bg_paint.set_color(Color::from_rgba8(r, g, b, (a / 3).max(40)));
            bg_paint.anti_alias = true;
            pixmap.fill_path(&path, &bg_paint, FillRule::Winding, xf, None);
            let sk_stroke = SkStroke {
                width: 1.1,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            };
            pixmap.stroke_path(&path, &paint, &sk_stroke, xf, None);
        }
    }

    egui::ColorImage::from_rgba_unmultiplied([px as usize, px as usize], pixmap.data())
}

#[derive(Default)]
pub struct IconCache {
    textures: HashMap<(IconId, Color32, u32), egui::TextureHandle>,
}

impl IconCache {
    pub fn texture(
        &mut self,
        ctx: &egui::Context,
        id: IconId,
        color: Color32,
        logical_size: f32,
    ) -> &egui::TextureHandle {
        let dpr = ctx.pixels_per_point().max(1.0);
        let px_size = (logical_size * dpr).round().max(12.0) as u32;
        self.textures
            .entry((id, color, px_size))
            .or_insert_with(|| {
                let img = rasterize_icon(id, color, px_size);
                ctx.load_texture(
                    format!(
                        "icon_{id:?}_{px_size}_{:02x}{:02x}{:02x}",
                        color.r(),
                        color.g(),
                        color.b()
                    ),
                    img,
                    egui::TextureOptions::LINEAR,
                )
            })
    }

    pub fn draw(
        &mut self,
        ui: &egui::Ui,
        id: IconId,
        center: Pos2,
        logical_size: f32,
        color: Color32,
    ) {
        let tex_id = self.texture(ui.ctx(), id, color, logical_size).id();
        let rect = Rect::from_center_size(center, Vec2::splat(logical_size));
        ui.painter().image(
            tex_id,
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
}

/// Shared chip surface and inside-border painter used by `icon_tile_button`,
/// Unified surface & border painter shared across `icon_tile_button`,
/// `tool_dock_button`, and `seg_button`. Always draws its 1px border inside the
/// allocated rect (`StrokeKind::Inside`, transparent at rest) so selecting,
/// hovering, or focusing a chip never shifts its size or neighbors.
#[allow(clippy::too_many_arguments)]
pub fn paint_chip_chrome(
    ui: &egui::Ui,
    rect: Rect,
    resp: &egui::Response,
    t: &ThemePalette,
    radius: u8,
    selected: bool,
    primary_filled: bool,
    transparent_idle: bool,
) -> Color32 {
    let enabled = ui.is_enabled();
    let colors = t.chip_colors(crate::theme::ChipState {
        selected,
        primary_filled,
        transparent_idle,
        hovered: enabled && resp.hovered(),
        pressed: enabled && resp.is_pointer_button_down_on(),
        focused: enabled && resp.has_focus(),
        enabled,
    });
    let painter = ui.painter();
    if colors.bg != Color32::TRANSPARENT {
        painter.rect_filled(rect, CornerRadius::same(radius), colors.bg);
    }
    // Always reserve the 1px inside border slot (transparent at rest).
    painter.rect_stroke(
        rect,
        CornerRadius::same(radius),
        Stroke::new(1.0_f32, colors.border),
        egui::StrokeKind::Inside,
    );
    colors.fg
}

pub fn icon_tile_button(
    ui: &mut egui::Ui,
    icons: &mut IconCache,
    t: &ThemePalette,
    id: IconId,
    active: bool,
    size: Vec2,
    icon_size: f32,
    transparent_idle: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let fg = paint_chip_chrome(
        ui,
        rect,
        &resp,
        t,
        CHIP_CORNER_RADIUS,
        active,
        false,
        transparent_idle,
    );
    icons.draw(ui, id, rect.center(), icon_size, fg);
    resp
}

#[allow(clippy::too_many_arguments)]
pub fn tool_dock_button(
    ui: &mut egui::Ui,
    icons: &mut IconCache,
    t: &ThemePalette,
    id: IconId,
    key_hint: &str,
    active: bool,
    btn_size: Vec2,
    icon_size: f32,
    hint_size: f32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(btn_size, Sense::click());
    let fg = paint_chip_chrome(ui, rect, &resp, t, CHIP_CORNER_RADIUS, active, false, false);
    let hint_col = if ui.is_enabled() {
        t.muted
    } else {
        t.btn_disabled_fg
    };
    let icon_center = if key_hint.is_empty() {
        rect.center()
    } else {
        egui::pos2(rect.center().x - 1.0, rect.center().y - 2.0)
    };
    icons.draw(ui, id, icon_center, icon_size, fg);
    if !key_hint.is_empty() {
        ui.painter().text(
            egui::pos2(rect.right() - 4.0, rect.bottom() - 2.5),
            egui::Align2::RIGHT_BOTTOM,
            key_hint,
            FontId::proportional(hint_size),
            hint_col,
        );
    }
    resp
}

pub fn seg_button(
    ui: &mut egui::Ui,
    icons: &mut IconCache,
    t: &ThemePalette,
    icon: Option<IconId>,
    label: &str,
    active: bool,
    primary_filled: bool,
    size: Vec2,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let fg = paint_chip_chrome(
        ui,
        rect,
        &resp,
        t,
        CHIP_CORNER_RADIUS,
        active,
        primary_filled,
        false,
    );
    let painter = ui.painter();
    let font_size = (size.y * 0.36).clamp(11.0, 15.5);
    let font = FontId::proportional(font_size);
    let galley = painter.layout_no_wrap(label.to_string(), font, fg);
    let text_w = galley.size().x;
    if let Some(icon_id) = icon {
        let icon_w = (size.y * 0.44).clamp(13.0, 20.0);
        let gap = (size.y * 0.16).clamp(5.0, 8.0);
        let total_w = icon_w + gap + text_w;
        let start_x = rect.center().x - total_w * 0.5;
        icons.draw(
            ui,
            icon_id,
            egui::pos2(start_x + icon_w * 0.5, rect.center().y),
            icon_w,
            fg,
        );
        painter.galley(
            egui::pos2(
                start_x + icon_w + gap,
                rect.center().y - galley.size().y * 0.5,
            ),
            galley,
            fg,
        );
    } else {
        painter.galley(
            egui::pos2(
                rect.center().x - text_w * 0.5,
                rect.center().y - galley.size().y * 0.5,
            ),
            galley,
            fg,
        );
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_icons_rasterize_cleanly() {
        for &id in ALL_ICONS {
            let img = rasterize_icon(id, Color32::from_rgb(0x1b, 0x1b, 0x1f), 32);
            assert_eq!(img.size, [32, 32]);
            let non_empty = img.pixels.iter().filter(|p| p.a() > 0).count();
            assert!(
                non_empty > 4,
                "icon {id:?} rendered fewer than 5 non-transparent pixels ({non_empty})"
            );
        }
    }
}
