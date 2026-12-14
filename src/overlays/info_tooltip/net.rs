use super::*;
use iced::widget::column;

/// The network dropdown's header height, and the process rows its kill list
/// shows. `size` reads both.
pub(super) const HEADER_H: f32 = 32.0;
pub(super) const PROCS_SHOWN: usize = 10;
/// Width of a process row's metric column. `size` reads it too.
pub(super) const METRIC_W: f32 = 180.0;

impl App {
    pub(super) fn render_net<'a>(
        &'a self,
        net: &'a crate::libraries::backend::NetMetrics,
        mut col: iced::widget::Column<'a, Message>,
        y_ref: &mut f32,
        ctx: TipCtx<'_>,
    ) -> iced::widget::Column<'a, Message> {
        let TipCtx {
            t,
            settings,
            spec,
            alpha,
            slope: tooltip_slope,
            ..
        } = ctx;
        let slant_right = spec.slant_right;
        let mut y = *y_ref;
        let a = crate::libraries::style::fade(alpha);
        let text_col = a(t.text);
        let muted = a(t.muted);
        let fs = settings.bar.tooltip_font_size;
        let gap = crate::libraries::style::GAP;
        let success = a(t.success);

        let header = header_row("NETWORK", text_col, fs, None);
        col = spec.push(col, &mut y, header, HEADER_H, gap);

        let stats_h = crate::libraries::style::text_row_h(fs);
        let stats_el = row![
            text(if net.iface.is_empty() {
                "—"
            } else {
                &net.iface
            })
            .size((fs) as f32)
            .color(text_col),
            text(" ▼ ")
                .size((fs.saturating_sub(2)) as f32)
                .color(success),
            text(&net.down_str).size((fs) as f32).bold().color(text_col),
            text(" ▲ ")
                .size((fs.saturating_sub(2)) as f32)
                .color(success),
            text(&net.up_str).size((fs) as f32).bold().color(text_col),
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into();
        col = spec.push(col, &mut y, stats_el, stats_h, gap);

        // Search Bar
        let bubble = self.shell.bubbles();
        col = col.push(crate::overlays::tooltip_common::slanted_search_bar(
            &self.search_query,
            Message::SearchChanged,
            t,
            alpha,
            &mut y,
            spec,
            fs,
            bubble,
            gap,
        ));

        // Process List
        let proc_h = crate::overlays::tooltip_common::proc_h(fs);
        let proc_gap = crate::overlays::tooltip_common::PROC_GAP;
        let mut procs_col = column![].spacing(proc_gap).width(Length::Fill);
        let q = self.search_query.to_lowercase();
        let inner_w = spec.inner_w().max(10.0);
        let mut shown = 0usize;
        for p in net
            .top_procs
            .iter()
            .filter(|p| crate::libraries::util::contains_ignore_case(&p.name, &q))
        {
            if shown == PROCS_SHOWN {
                break;
            }
            shown += 1;
            let proc_row = crate::overlays::tooltip_common::proc_kill_row(
                crate::overlays::tooltip_common::truncate_proc_name(&p.name),
                p.metric.clone(),
                METRIC_W,
                Message::KillProcess(p.pid),
                t,
                fs,
                alpha,
                inner_w,
                proc_h,
                slant_right,
                tooltip_slope,
                bubble,
            );
            procs_col = spec.push(procs_col, &mut y, proc_row, proc_h, proc_gap);
        }
        if shown > 0 {
            col = col.push(procs_col);
        } else {
            let empty_el: Element<'a, Message> = container(
                text(if net.top_procs.is_empty() {
                    "(no active network procs)"
                } else {
                    "(no match)"
                })
                .size((fs.saturating_sub(4).max(9)) as f32)
                .color(muted)
                .wrapping(iced::widget::text::Wrapping::None),
            )
            .into();
            col = spec.push(col, &mut y, empty_el, 20.0, 0.0);
        }
        *y_ref = y;
        col
    }
}
