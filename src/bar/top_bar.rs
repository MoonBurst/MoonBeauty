use iced::widget::{column, container, row, Row, Stack};
use iced::{Alignment, Element, Length};

use super::capsules::{CapsuleAction, CapsuleRenderer};
use super::geometry::{
    left_children, left_tall_positions, region_capsule_slants, right_children,
    right_tall_positions, side_entries, slots_width, BarRegion, SideSlot,
};
use crate::bar::background;
use crate::bar::tray::TrayItem;
use crate::libraries::backend::UnifiedTelemetry;
use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::style::shape_box::{ShapeBox, SlantSide};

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
        let pad_x = crate::bar::geometry::BAR_PADDING_X;
        let sw = crate::bar::tooltip_spawn::bar_screen_width(settings) as f32;
        let is_tall = |id: &String| super::geometry::is_tall_module(settings, id);
        let item_natural_w = |id: &String| -> f32 {
            if id.as_str() == "tray" {
                settings.bar.tray_width as f32
            } else {
                crate::bar::capsules::natural_width(id)
            }
        };
        // Keep each side group in its configured order. A tall module stays
        // in its slot as a spacer in its own row, and is drawn over both rows.
        let r1_left = side_entries(settings, &settings.modules.bar_left, BarRegion::Left, None);
        let r1_right = side_entries(settings, &settings.modules.bar_right, BarRegion::Right, None);
        let r2_left = if has_bottom_row {
            side_entries(settings, &settings.modules.bar_bottom, BarRegion::Left, Some("left"))
        } else {
            Vec::new()
        };
        let r2_right = if has_bottom_row {
            side_entries(
                settings,
                &settings.modules.bar_bottom,
                BarRegion::Right,
                Some("right"),
            )
        } else {
            Vec::new()
        };
        let has_tall = |entries: &[(&String, bool)]| entries.iter().any(|(_, tall)| *tall);
        let entries_natural_w = |entries: &[(&String, bool)]| -> f32 {
            if entries.is_empty() {
                return 0.0;
            }
            let widths: f32 = entries.iter().map(|(id, _)| item_natural_w(id)).sum();
            widths + spacing_natural * (entries.len() - 1) as f32
        };
        let r1_left_tall_nat = left_tall_positions(
            &r1_left,
            pad_x,
            spacing_natural,
            &|id| item_natural_w(id),
        );
        let r2_left_tall_nat = left_tall_positions(
            &r2_left,
            bottom_pad,
            spacing_natural,
            &|id| item_natural_w(id),
        );
        let r1_right_tall_nat = right_tall_positions(
            &r1_right,
            pad_x,
            sw,
            spacing_natural,
            entries_natural_w(&r1_right),
            &|id| item_natural_w(id),
        );
        let r2_right_tall_nat = right_tall_positions(
            &r2_right,
            bottom_pad,
            sw,
            spacing_natural,
            entries_natural_w(&r2_right),
            &|id| item_natural_w(id),
        );
        let right_clear_nat =
            |own: &[(&String, bool)], other: &[(&String, f32, f32)], row_pad: f32| -> f32 {
                if own.is_empty() || has_tall(own) || other.is_empty() {
                    return 0.0;
                }
                let min_left = other
                    .iter()
                    .map(|(_, x, _)| *x)
                    .fold(f32::INFINITY, f32::min);
                ((sw - row_pad) - min_left).max(0.0)
            };
        let (avail1, avail2, row1_w, row2_w, side_fit) = {
            let r1_right_clear = right_clear_nat(&r1_right, &r2_right_tall_nat, pad_x);
            let r2_right_clear = right_clear_nat(&r2_right, &r1_right_tall_nat, bottom_pad);
            let row_total = |ids: &[String]| -> f32 {
                let n = ids
                    .iter()
                    .filter(|id| settings.capsule_enabled(id) && !is_tall(id))
                    .count();
                let mut sum = 0.0_f32;
                for (i, id) in ids
                    .iter()
                    .filter(|id| settings.capsule_enabled(id) && !is_tall(id))
                    .enumerate()
                {
                    // The tray counts at the width it asks for, not the width it
                    // got last frame, or the squeeze would feed back into itself.
                    // Natural widths, not the drawn ones: the shrink below
                    // must not feed back into the width it is computed from.
                    let w = item_natural_w(id);
                    sum += if i + 1 < n { w + spacing_natural } else { w };
                }
                sum
            };
            let bottom_center_total = {
                let mut n = 0usize;
                let mut sum = 0.0_f32;
                for id in settings.modules.bar_bottom.iter().filter(|id| {
                    settings.capsule_enabled(id)
                        && !is_tall(id)
                        && settings.bottom_align(id) == "center"
                }) {
                    sum += item_natural_w(id);
                    n += 1;
                }
                if n > 1 {
                    sum += spacing_natural * (n - 1) as f32;
                }
                sum
            };
            let r1_left_slots_nat = left_children(
                &r1_left,
                &r2_left_tall_nat,
                pad_x,
                spacing_natural,
                &|id| item_natural_w(id),
            );
            let r2_left_slots_nat = left_children(
                &r2_left,
                &r1_left_tall_nat,
                bottom_pad,
                spacing_natural,
                &|id| item_natural_w(id),
            );
            let r1_right_slots_nat =
                right_children(&r1_right, r1_right_clear, &|id| item_natural_w(id));
            let r2_right_slots_nat =
                right_children(&r2_right, r2_right_clear, &|id| item_natural_w(id));
            let left1_w = slots_width(&r1_left_slots_nat, spacing_natural, &|id| {
                item_natural_w(id)
            });
            let left2_w = slots_width(&r2_left_slots_nat, spacing_natural, &|id| {
                item_natural_w(id)
            });
            let right1_w = slots_width(&r1_right_slots_nat, spacing_natural, &|id| {
                item_natural_w(id)
            });
            let right2_w = slots_width(&r2_right_slots_nat, spacing_natural, &|id| {
                item_natural_w(id)
            });
            let center1_w = row_total(&settings.modules.bar_center);
            let center2_w = bottom_center_total;
            let row1 = left1_w + center1_w + right1_w;
            let row2 = left2_w + center2_w + right2_w;
            let side_fit = |left_w: f32, right_w: f32, center_w: f32, pad: f32| -> f32 {
                // The center group is centered on the screen, not between the
                // side groups. Keep a wide side group clear of it.
                let avail_side = (sw / 2.0 - pad - center_w * 0.5).max(1.0);
                let mut s = 1.0_f32;
                if left_w > avail_side {
                    s = s.min(avail_side / left_w);
                }
                if right_w > avail_side {
                    s = s.min(avail_side / right_w);
                }
                s.clamp(super::geometry::MIN_FIT_SCALE, 1.0)
            };
            let side_fit = side_fit(left1_w, right1_w, center1_w, pad_x).min(side_fit(
                left2_w,
                right2_w,
                center2_w,
                if has_bottom_row { bottom_pad } else { pad_x },
            ));
            let top_avail = sw - 2.0 * pad_x;
            let bottom_avail = if has_bottom_row {
                sw - 2.0 * bottom_pad
            } else {
                top_avail
            };
            (top_avail, bottom_avail, row1, row2, side_fit)
        };
        // A row wider than the bar draws its last modules past the output's
        // edge, where they can be neither seen nor clicked. Shrink every
        // capsule by one common scale instead, so the whole bar stays on
        // screen (and the tray keeps its share instead of absorbing the lot).
        let fit = super::geometry::fit_scale(row1_w, avail1)
            .min(super::geometry::fit_scale(row2_w, avail2))
            .min(side_fit);
        let spacing_px = spacing_natural * fit;
        crate::bar::capsules::set_fit_scale(fit);
        let item_drawn_w = |id: &String| -> f32 {
            let nw = item_natural_w(id);
            (nw * fit).clamp(nw.min(crate::bar::geometry::FIT_MIN_CAPSULE_W), nw)
        };
        let entries_drawn_w = |entries: &[(&String, bool)]| -> f32 {
            if entries.is_empty() {
                return 0.0;
            }
            let widths: f32 = entries.iter().map(|(id, _)| item_drawn_w(id)).sum();
            widths + spacing_px * (entries.len() - 1) as f32
        };
        let r1_left_tall = left_tall_positions(
            &r1_left,
            pad_x,
            spacing_px,
            &|id| item_drawn_w(id),
        );
        let r2_left_tall = left_tall_positions(
            &r2_left,
            bottom_pad,
            spacing_px,
            &|id| item_drawn_w(id),
        );
        let r1_right_tall = right_tall_positions(
            &r1_right,
            pad_x,
            sw,
            spacing_px,
            entries_drawn_w(&r1_right),
            &|id| item_drawn_w(id),
        );
        let r2_right_tall = right_tall_positions(
            &r2_right,
            bottom_pad,
            sw,
            spacing_px,
            entries_drawn_w(&r2_right),
            &|id| item_drawn_w(id),
        );
        let right_clear_drawn =
            |own: &[(&String, bool)], other: &[(&String, f32, f32)], row_pad: f32| -> f32 {
                if own.is_empty() || has_tall(own) || other.is_empty() {
                    return 0.0;
                }
                let min_left = other
                    .iter()
                    .map(|(_, x, _)| *x)
                    .fold(f32::INFINITY, f32::min);
                ((sw - row_pad) - min_left).max(0.0)
            };
        let r1_right_clear = right_clear_drawn(&r1_right, &r2_right_tall, pad_x);
        let r2_right_clear = right_clear_drawn(&r2_right, &r1_right_tall, bottom_pad);
        let spacer = |w: f32| -> Element<'a, TopBarMessage> {
            container(iced::widget::space::horizontal())
                .width(Length::Fixed(w.max(0.0)))
                .into()
        };

        let (left_sl, left_sr, _) =
            region_capsule_slants(&settings.bar.slant_mode, BarRegion::Left, 0, 0);
        let (right_sl, right_sr, _) =
            region_capsule_slants(&settings.bar.slant_mode, BarRegion::Right, 0, 0);

        let r1_left_slots = left_children(
            &r1_left,
            &r2_left_tall,
            pad_x,
            spacing_px,
            &|id| item_drawn_w(id),
        );
        let r2_left_slots = left_children(
            &r2_left,
            &r1_left_tall,
            bottom_pad,
            spacing_px,
            &|id| item_drawn_w(id),
        );
        let r1_right_slots = right_children(&r1_right, r1_right_clear, &|id| item_drawn_w(id));
        let r2_right_slots = right_children(&r2_right, r2_right_clear, &|id| item_drawn_w(id));
        let render_slots = |slots: &[SideSlot], is_left: bool| -> Row<'a, TopBarMessage> {
            let mut r = Row::new().spacing(spacing_px).align_y(Alignment::Center);
            for slot in slots {
                match slot {
                    SideSlot::Spacer(w) => r = r.push(spacer(*w)),
                    SideSlot::Capsule(id) => {
                        let (sl, sr, region) = if is_left {
                            (left_sl, left_sr, "left")
                        } else {
                            (right_sl, right_sr, "right")
                        };
                        r = r.push(render_capsule_slot(
                            id, telemetry, theme, settings, sl, sr, region,
                        ));
                    }
                }
            }
            r
        };
        let left_row = render_slots(&r1_left_slots, true);
        let right_row = render_slots(&r1_right_slots, false);
        let bottom_left = render_slots(&r2_left_slots, true);
        let bottom_right = render_slots(&r2_right_slots, false);

        let mut center_row = Row::new().spacing(spacing_px).align_y(Alignment::Center);
        let center_ids: Vec<&String> = settings
            .modules
            .bar_center
            .iter()
            .filter(|id| settings.capsule_enabled(id) && !is_tall(id))
            .collect();
        let center_count = center_ids.len();

        for (i, id) in center_ids.iter().enumerate() {
            let (sl, sr, _) =
                region_capsule_slants(&settings.bar.slant_mode, BarRegion::Center, i, center_count);
            center_row = center_row.push(render_capsule_slot(
                id, telemetry, theme, settings, sl, sr, "center",
            ));
        }

        let bottom_center_items: Vec<&String> = settings
            .modules
            .bar_bottom
            .iter()
            .filter(|id| {
                settings.capsule_enabled(id)
                    && !is_tall(id)
                    && settings.bottom_align(id) == "center"
            })
            .collect();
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

        let bar_shape = background::bar_shape(settings, theme);
        let bar_h = settings.bar.bar_height as f32;
        let total_h = settings.bar_total_height() as f32;
        let bg_enabled = background::enabled(settings);
        let now_ms = crate::libraries::util::now_epoch_ms();
        // One background covers the whole bar. When the second row is in use
        // it is drawn as one tall bar with two content layers, so no border
        // line splits the two rows. The slant run scales with the height so
        // the edge keeps the same angle as a single row. With a background
        // image or GIF set, the picture fills the shape under the border.
        let make_background = |h: f32| -> Element<'a, TopBarMessage> {
            let slant_width = theme.slant_width * 1.5 * (h / bar_h);
            let shape_box = |fill: iced::Color| {
                ShapeBox::new()
                    .shape(bar_shape)
                    .background(fill)
                    .border(theme.border, theme.border_width)
                    .slant_width(slant_width)
                    .size(Length::Fill, Length::Fixed(h))
            };
            if bg_enabled {
                if let Some(handle) =
                    background::frame_handle(settings, theme, bar_shape, h, now_ms)
                {
                    return Stack::new()
                        .push(
                            iced::widget::image(handle)
                                .width(Length::Fill)
                                .height(Length::Fixed(h))
                                .content_fit(iced::ContentFit::Fill),
                        )
                        .push(shape_box(iced::Color::TRANSPARENT).view())
                        .into();
                }
            }
            shape_box(theme.background).view()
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
                Stack::new().push(make_background(total_h)).push(
                    container(column![row1, bottom_content])
                        .width(Length::Fill)
                        .height(Length::Fixed(total_h)),
                ),
            )
            .width(Length::Fill)
            .height(Length::Fixed(total_h));
            Stack::new().push(tall)
        } else {
            let single = container(Stack::new().push(make_background(bar_h)).push(row1))
                .width(Length::Fill)
                .height(Length::Fixed(bar_h));
            Stack::new().push(single)
        };

        // Tall custom modules cover both rows. Each is drawn at the slot it
        // keeps in its own row list, and the rows keep that width free with
        // spacer elements.
        if has_bottom_row {
            let tall_box_h = (total_h - 2.0 * super::geometry::BAR_PADDING_Y).max(1.0);
            let mut overlays: Vec<(&String, f32, f32, bool)> = Vec::new();
            for (id, x, w) in r1_left_tall.iter().chain(r2_left_tall.iter()) {
                overlays.push((*id, *x, *w, false));
            }
            for (id, x, w) in r1_right_tall.iter().chain(r2_right_tall.iter()) {
                overlays.push((*id, *x, *w, true));
            }
            for (id, x, w, is_right) in overlays {
                let (sl, sr, region, padding, align_x) = if is_right {
                    (
                        right_sl,
                        right_sr,
                        "right",
                        iced::Padding {
                            top: super::geometry::BAR_PADDING_Y,
                            right: ((sw - (x + w)) - shift_x).max(0.0),
                            bottom: super::geometry::BAR_PADDING_Y,
                            left: 0.0,
                        },
                        Alignment::End,
                    )
                } else {
                    (
                        left_sl,
                        left_sr,
                        "left",
                        iced::Padding {
                            top: super::geometry::BAR_PADDING_Y,
                            right: 0.0,
                            bottom: super::geometry::BAR_PADDING_Y,
                            left: (x + shift_x).max(0.0),
                        },
                        Alignment::Start,
                    )
                };
                let mut tall_row = Row::new()
                    .spacing(spacing_px)
                    .align_y(Alignment::Center)
                    .height(Length::Fixed(tall_box_h));
                tall_row = tall_row.push(render_capsule_slot(
                    id.as_str(), telemetry, theme, settings, sl, sr, region,
                ));
                let overlay = container(tall_row)
                    .width(Length::Fill)
                    .height(Length::Fixed(total_h))
                    .padding(padding)
                    .align_x(align_x)
                    .align_y(Alignment::Center);
                layered = layered.push(overlay);
            }
        }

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
