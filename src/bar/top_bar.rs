use iced::widget::{column, container, row, Row, Stack};
use iced::{Alignment, Element, Length};

use super::capsules::{CapsuleAction, CapsuleRenderer};
use super::geometry::{region_capsule_slants, BarRegion};
use crate::bar::tray::TrayItem;
use crate::libraries::backend::UnifiedTelemetry;
use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{ShapeBox, ShapeType, SlantSide};

#[derive(Debug, Clone)]
pub enum TopBarMessage {
    Action(Box<CapsuleAction>),
    Noop,
}

pub struct TopBar;

#[allow(clippy::too_many_arguments)]
fn render_capsule_slot<'a>(
    id: &str,
    telemetry: &'a UnifiedTelemetry,
    theme: &ShellTheme,
    settings: &ShellSettings,
    sl: SlantSide,
    sr: SlantSide,
    region: &str,
) -> Element<'a, TopBarMessage> {
    // The tray's slot always holds its collapsed pill; the expanded one is
    // drawn over the bar (see `view`), so it never has to fit in the row.
    CapsuleRenderer::render(
        id,
        telemetry,
        theme,
        settings,
        sl,
        sr,
        &settings.bar.module_shape,
        region,
        |a| TopBarMessage::Action(Box::new(a)),
    )
}

impl TopBar {
    pub fn view<'a>(
        settings: &ShellSettings,
        theme: &ShellTheme,
        telemetry: &'a UnifiedTelemetry,
        tray_expanded: bool,
        tray_items: &'a [TrayItem],
        tray_anim_width: f32,
        burn_in_x: i32,
    ) -> Element<'a, TopBarMessage> {
        let shift_x = burn_in_x as f32;
        let spacing_natural = settings.bar.safe_capsule_spacing() as f32;

        // A bar whose modules are wider than its content row squeezes its last
        // module instead of shifting the others, so the tray gets less than
        // `tray_width`. Work out what it will get before drawing: the tray's
        // own width, and the geometry of every dropdown measured after it, has
        // to be the width the bar actually lays out.
        // What the row has to work with, and what its modules need at their
        // natural size.
        let has_bottom_row = settings.has_second_bar_row();
        let bottom_pad = super::geometry::bottom_row_padding_x(settings, theme);
        let (avail1, avail2, row1_w, row2_w) = {
            let sw = crate::bar::tooltip_spawn::bar_screen_width(settings) as f32;
            let visible = |id: &String| settings.capsule_enabled(id);
            let row_total = |ids: &[String]| -> f32 {
                let n = ids.iter().filter(|id| visible(id)).count();
                let mut sum = 0.0_f32;
                for (i, id) in ids.iter().filter(|id| visible(id)).enumerate() {
                    // The tray counts at the width it asks for, not the width it
                    // got last frame, or the squeeze would feed back into itself.
                    // Natural widths, not the drawn ones: the shrink below
                    // must not feed back into the width it is computed from.
                    let w = if id.as_str() == "tray" {
                        settings.bar.tray_width as f32
                    } else {
                        crate::bar::capsules::natural_width(id)
                    };
                    sum += if i + 1 < n { w + spacing_natural } else { w };
                }
                sum
            };
            let row1 = row_total(&settings.modules.bar_left)
                + row_total(&settings.modules.bar_center)
                + row_total(&settings.modules.bar_right);
            let bottom_group_total = |align: &str| -> f32 {
                let mut n = 0usize;
                let mut sum = 0.0_f32;
                for id in settings
                    .modules
                    .bar_bottom
                    .iter()
                    .filter(|id| visible(id) && settings.bottom_align(id) == align)
                {
                    let w = if id.as_str() == "tray" {
                        settings.bar.tray_width as f32
                    } else {
                        crate::bar::capsules::natural_width(id)
                    };
                    sum += w;
                    n += 1;
                }
                if n > 1 {
                    sum += spacing_natural * (n - 1) as f32;
                }
                sum
            };
            let row2 = bottom_group_total("left")
                + bottom_group_total("center")
                + bottom_group_total("right");
            let top_avail = sw - 2.0 * super::geometry::BAR_PADDING_X;
            let bottom_avail = if has_bottom_row {
                sw - 2.0 * bottom_pad
            } else {
                top_avail
            };
            (top_avail, bottom_avail, row1, row2)
        };
        // A row wider than the bar draws its last modules past the output's
        // edge, where they can be neither seen nor clicked. Shrink every
        // capsule by one common scale instead, so the whole bar stays on
        // screen (and the tray keeps its share instead of absorbing the lot).
        let fit = super::geometry::fit_scale(row1_w, avail1)
            .min(super::geometry::fit_scale(row2_w, avail2));
        let spacing_px = spacing_natural * fit;
        crate::bar::capsules::set_fit_scale(fit);

        let (left_sl, left_sr, _) =
            region_capsule_slants(&settings.bar.slant_mode, BarRegion::Left, 0, 0);
        let (right_sl, right_sr, _) =
            region_capsule_slants(&settings.bar.slant_mode, BarRegion::Right, 0, 0);

        let mut left_row = Row::new().spacing(spacing_px).align_y(Alignment::Center);
        for id in &settings.modules.bar_left {
            if settings.capsule_enabled(id) {
                left_row = left_row.push(render_capsule_slot(
                    id, telemetry, theme, settings, left_sl, left_sr, "left",
                ));
            }
        }

        let mut center_row = Row::new().spacing(spacing_px).align_y(Alignment::Center);
        let center_ids: Vec<&String> = settings
            .modules
            .bar_center
            .iter()
            .filter(|id| settings.capsule_enabled(id))
            .collect();
        let center_count = center_ids.len();

        for (i, id) in center_ids.iter().enumerate() {
            let (sl, sr, _) =
                region_capsule_slants(&settings.bar.slant_mode, BarRegion::Center, i, center_count);
            center_row = center_row.push(render_capsule_slot(
                id, telemetry, theme, settings, sl, sr, "center",
            ));
        }

        let mut right_row = Row::new().spacing(spacing_px).align_y(Alignment::Center);
        for id in &settings.modules.bar_right {
            if settings.capsule_enabled(id) {
                right_row = right_row.push(render_capsule_slot(
                    id, telemetry, theme, settings, right_sl, right_sr, "right",
                ));
            }
        }

        let bottom_group = |align: &str| -> Vec<&String> {
            settings
                .modules
                .bar_bottom
                .iter()
                .filter(|id| settings.capsule_enabled(id) && settings.bottom_align(id) == align)
                .collect()
        };
        let bottom_left_items = bottom_group("left");
        let bottom_center_items = bottom_group("center");
        let bottom_right_items = bottom_group("right");

        let mut bottom_left = Row::new().spacing(spacing_px).align_y(Alignment::Center);
        for id in &bottom_left_items {
            bottom_left = bottom_left.push(render_capsule_slot(
                id, telemetry, theme, settings, left_sl, left_sr, "left",
            ));
        }

        let bottom_center_count = bottom_center_items.len();
        let mut bottom_center = Row::new().spacing(spacing_px).align_y(Alignment::Center);
        for (i, id) in bottom_center_items.iter().enumerate() {
            let (sl, sr, _) = region_capsule_slants(
                &settings.bar.slant_mode,
                BarRegion::Center,
                i,
                bottom_center_count,
            );
            bottom_center = bottom_center.push(render_capsule_slot(
                id, telemetry, theme, settings, sl, sr, "center",
            ));
        }

        let mut bottom_right = Row::new().spacing(spacing_px).align_y(Alignment::Center);
        for id in &bottom_right_items {
            bottom_right = bottom_right.push(render_capsule_slot(
                id, telemetry, theme, settings, right_sl, right_sr, "right",
            ));
        }

        // Summary log every time tray state changes
        {
            use std::sync::atomic::{AtomicBool, Ordering};
            static LAST_EXPANDED: AtomicBool = AtomicBool::new(false);
            let was = LAST_EXPANDED.swap(tray_expanded, Ordering::Relaxed);
            if was != tray_expanded {
                let mut total = 0.0f32;
                let mut count = 0;
                for id in settings
                    .modules
                    .bar_left
                    .iter()
                    .chain(settings.modules.bar_center.iter())
                    .chain(settings.modules.bar_right.iter())
                    .chain(settings.modules.bar_bottom.iter())
                {
                    if settings.capsule_enabled(id) {
                        if let Some(w) = super::capsules::lookup_width(id) {
                            total += w;
                            count += 1;
                        }
                    }
                }
                eprintln!(
                    "[bar-layout] {} visible capsules, sum={:.1}px",
                    count, total
                );
            }
        }

        let bar_shape = match settings.bar.bar_shape.as_str() {
            "hexagon" => ShapeType::Hexagon {
                cut: (theme.slant_width * 1.5) as u16,
            },
            "rounded" => ShapeType::Rounded(((theme.slant_width * 1.5) as u16).max(4)),
            "flat" => ShapeType::Flat,
            _ => ShapeType::Slant {
                left: SlantSide::Left,
                right: SlantSide::Right,
            },
        };

        let bar_h = settings.bar.bar_height as f32;
        let total_h = settings.bar_total_height() as f32;
        // One background covers the whole bar. When the second row is in use
        // it is drawn as one tall bar with two content layers, so no border
        // line splits the two rows. The slant run scales with the height so
        // the edge keeps the same angle as a single row.
        let make_background = |h: f32| {
            ShapeBox::new()
                .shape(bar_shape)
                .background(theme.background)
                .border(theme.border, theme.border_width)
                .slant_width(theme.slant_width * 1.5 * (h / bar_h))
                .size(Length::Fill, Length::Fixed(h))
        };

        let edges_content = row![left_row, iced::widget::space::horizontal(), right_row,]
            .padding(iced::Padding {
                top: crate::bar::geometry::BAR_PADDING_Y,
                right: (crate::bar::geometry::BAR_PADDING_X - shift_x).max(0.0),
                bottom: crate::bar::geometry::BAR_PADDING_Y,
                left: (crate::bar::geometry::BAR_PADDING_X + shift_x).max(0.0),
            })
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .height(Length::Fixed(bar_h));
        // Center the middle group on the screen itself, not between the left
        // and right groups. For an odd group shift it so the middle capsule
        // sits on the screen center; the wider side padding does the shift.
        let pad_x = crate::bar::geometry::BAR_PADDING_X;
        let center_shift = super::geometry::group_center_shift(&center_ids, spacing_px);
        let (center_left, center_right) = if center_shift > 0.0 {
            (pad_x, pad_x + 2.0 * center_shift)
        } else {
            (pad_x - 2.0 * center_shift, pad_x)
        };
        let center_content = container(center_row)
            .padding(iced::Padding {
                top: super::geometry::BAR_PADDING_Y,
                bottom: super::geometry::BAR_PADDING_Y,
                left: (center_left + shift_x).max(0.0),
                right: (center_right - shift_x).max(0.0),
            })
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .height(Length::Fixed(bar_h));
        let content = Stack::new().push(edges_content).push(center_content);
        let row1 = content;

        let mut layered = if has_bottom_row {
            let bottom_edges = row![bottom_left, iced::widget::space::horizontal(), bottom_right,]
                .padding(iced::Padding {
                    top: crate::bar::geometry::BAR_PADDING_Y,
                    right: (bottom_pad - shift_x).max(0.0),
                    bottom: crate::bar::geometry::BAR_PADDING_Y,
                    left: (bottom_pad + shift_x).max(0.0),
                })
                .align_y(Alignment::Center)
                .width(Length::Fill)
                .height(Length::Fixed(bar_h));
            let bottom_shift =
                super::geometry::group_center_shift(&bottom_center_items, spacing_px);
            let (bottom_left_pad, bottom_right_pad) = if bottom_shift > 0.0 {
                (pad_x, pad_x + 2.0 * bottom_shift)
            } else {
                (pad_x - 2.0 * bottom_shift, pad_x)
            };
            let bottom_center_layer = container(bottom_center)
                .padding(iced::Padding {
                    top: super::geometry::BAR_PADDING_Y,
                    bottom: super::geometry::BAR_PADDING_Y,
                    left: (bottom_left_pad + shift_x).max(0.0),
                    right: (bottom_right_pad - shift_x).max(0.0),
                })
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .width(Length::Fill)
                .height(Length::Fixed(bar_h));
            let bottom_content = Stack::new().push(bottom_edges).push(bottom_center_layer);
            let tall = container(
                Stack::new().push(make_background(total_h).view()).push(
                    container(column![row1, bottom_content])
                        .width(Length::Fill)
                        .height(Length::Fixed(total_h)),
                ),
            )
            .width(Length::Fill)
            .height(Length::Fixed(total_h));
            Stack::new().push(tall)
        } else {
            let single = container(Stack::new().push(make_background(bar_h).view()).push(row1))
                .width(Length::Fill)
                .height(Length::Fixed(bar_h));
            Stack::new().push(single)
        };

        // The expanded tray is drawn over the bar, right-aligned, instead of
        // taking room in the row. On a bar whose modules already fill it there
        // is no room to take: the row squeezed the expansion down to nothing,
        // so the tray could not be opened at all. Growing over its neighbours
        // works whatever the bar's content adds up to.
        if tray_expanded || tray_anim_width > settings.bar.tray_width as f32 + 0.5 {
            let pill = crate::bar::capsules::tray::render_expanded(
                tray_items,
                theme,
                settings,
                right_sl,
                right_sr,
                "right",
                tray_anim_width,
                |a| TopBarMessage::Action(Box::new(a)),
            );
            let tray_on_bottom =
                has_bottom_row && settings.modules.bar_bottom.iter().any(|x| x == "tray");
            let pill_pad = if tray_on_bottom {
                bottom_pad
            } else {
                crate::bar::geometry::BAR_PADDING_X
            };
            let pill_row = container(pill)
                .width(Length::Fill)
                .height(Length::Fixed(bar_h))
                .padding(iced::Padding {
                    top: crate::bar::geometry::BAR_PADDING_Y,
                    right: (pill_pad - shift_x).max(0.0),
                    bottom: crate::bar::geometry::BAR_PADDING_Y,
                    left: (pill_pad + shift_x).max(0.0),
                })
                .align_x(Alignment::End)
                .align_y(Alignment::Center);
            layered = layered.push(
                container(pill_row)
                    .width(Length::Fill)
                    .height(Length::Fixed(total_h))
                    .align_y(if tray_on_bottom {
                        Alignment::End
                    } else {
                        Alignment::Start
                    }),
            );
        }
        layered.into()
    }
}
