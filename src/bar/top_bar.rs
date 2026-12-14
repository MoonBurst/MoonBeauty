use iced::widget::{container, row, Row, Stack};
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
    ) -> Element<'a, TopBarMessage> {
        let spacing_px = settings.bar.capsule_spacing as f32;

        // A bar whose modules are wider than its content row squeezes its last
        // module instead of shifting the others, so the tray gets less than
        // `tray_width`. Work out what it will get before drawing: the tray's
        // own width, and the geometry of every dropdown measured after it, has
        // to be the width the bar actually lays out.
        // What the row has to work with, and what its modules need at their
        // natural size.
        let (avail, total) = {
            let sw = crate::bar::tooltip_spawn::get_screen_width_for(
                crate::bar::tooltip_spawn::bar_output(settings).as_deref(),
            ) as f32;
            let visible = |id: &String| settings.capsule_enabled(id);
            let rows = [
                &settings.modules.bar_left,
                &settings.modules.bar_center,
                &settings.modules.bar_right,
            ];
            let mut total = 0.0_f32;
            for row in rows {
                let n = row.iter().filter(|id| visible(id)).count();
                for (i, id) in row.iter().filter(|id| visible(id)).enumerate() {
                    // The tray counts at the width it asks for, not the width it
                    // got last frame, or the squeeze would feed back into itself.
                    // Natural widths, not the drawn ones: the shrink below
                    // must not feed back into the width it is computed from.
                    let w = if id.as_str() == "tray" {
                        settings.bar.tray_width as f32
                    } else {
                        crate::bar::capsules::natural_width(id)
                    };
                    total += if i + 1 < n { w + spacing_px } else { w };
                }
            }
            (sw - 2.0 * super::geometry::BAR_PADDING_X, total)
        };
        // A row wider than the bar draws its last modules past the output's
        // edge, where they can be neither seen nor clicked. Shrink every
        // capsule by one common scale instead, so the whole bar stays on
        // screen (and the tray keeps its share instead of absorbing the lot).
        crate::bar::capsules::set_fit_scale(super::geometry::fit_scale(total, avail));

        let mut left_row = Row::new().spacing(spacing_px).align_y(Alignment::Center);
        for id in &settings.modules.bar_left {
            if settings.capsule_enabled(id) {
                let (sl, sr, _) =
                    region_capsule_slants(&settings.bar.slant_mode, BarRegion::Left, 0, 0);
                left_row = left_row.push(render_capsule_slot(
                    id, telemetry, theme, settings, sl, sr, "left",
                ));
            }
        }

        let mut center_row = Row::new().spacing(spacing_px).align_y(Alignment::Center);
        let visible_center = || {
            settings
                .modules
                .bar_center
                .iter()
                .filter(|id| settings.capsule_enabled(id))
        };
        let center_count = visible_center().count();

        for (i, id) in visible_center().enumerate() {
            let (sl, sr, _) =
                region_capsule_slants(&settings.bar.slant_mode, BarRegion::Center, i, center_count);
            center_row = center_row.push(render_capsule_slot(
                id, telemetry, theme, settings, sl, sr, "center",
            ));
        }

        let mut right_row = Row::new().spacing(spacing_px).align_y(Alignment::Center);
        for id in &settings.modules.bar_right {
            if settings.capsule_enabled(id) {
                let (sl, sr, _) =
                    region_capsule_slants(&settings.bar.slant_mode, BarRegion::Right, 0, 0);
                right_row = right_row.push(render_capsule_slot(
                    id, telemetry, theme, settings, sl, sr, "right",
                ));
            }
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

        let bar_background = ShapeBox::new()
            .shape(bar_shape)
            .background(theme.background)
            .border(theme.border, theme.border_width)
            .slant_width(theme.slant_width * 1.5)
            .size(Length::Fill, Length::Fixed(settings.bar.bar_height as f32));

        let content = row![
            left_row,
            iced::widget::space::horizontal(),
            center_row,
            iced::widget::space::horizontal(),
            right_row,
        ]
        .padding([
            crate::bar::geometry::BAR_PADDING_Y as u16,
            crate::bar::geometry::BAR_PADDING_X as u16,
        ])
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .height(Length::Fixed(settings.bar.bar_height as f32));

        let mut layered = Stack::new().push(
            container(Stack::new().push(bar_background.view()).push(content))
                .width(Length::Fill)
                .height(Length::Fixed(settings.bar.bar_height as f32)),
        );

        // The expanded tray is drawn over the bar, right-aligned, instead of
        // taking room in the row. On a bar whose modules already fill it there
        // is no room to take: the row squeezed the expansion down to nothing,
        // so the tray could not be opened at all. Growing over its neighbours
        // works whatever the bar's content adds up to.
        if tray_expanded || tray_anim_width > settings.bar.tray_width as f32 + 0.5 {
            let (sl, sr, _) =
                region_capsule_slants(&settings.bar.slant_mode, BarRegion::Right, 0, 0);
            let pill = crate::bar::capsules::tray::render_expanded(
                tray_items,
                theme,
                settings,
                sl,
                sr,
                "right",
                tray_anim_width,
                |a| TopBarMessage::Action(Box::new(a)),
            );
            layered = layered.push(
                container(pill)
                    .width(Length::Fill)
                    .height(Length::Fixed(settings.bar.bar_height as f32))
                    .padding([
                        crate::bar::geometry::BAR_PADDING_Y as u16,
                        crate::bar::geometry::BAR_PADDING_X as u16,
                    ])
                    .align_x(Alignment::End)
                    .align_y(Alignment::Center),
            );
        }
        layered.into()
    }
}
