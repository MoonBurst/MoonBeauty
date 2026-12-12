use super::*;
use iced::widget::column;

impl App {
    pub(super) fn render_net<'a>(
        &'a self,
        net: &'a crate::libraries::backend::NetMetrics,
        mut col: iced::widget::Column<'a, Message>,
        y_ref: &mut f32,
        t: &ShellTheme,
        settings: &ShellSettings,
        _total_h: f32,
        _slant_h: f32,
        slant_right: bool,
        safe: f32,
        _w_f: f32,
        alpha: f32,
        tooltip_slope: f32,
    ) -> iced::widget::Column<'a, Message> {
        let mut y = *y_ref;
        let a = move |color: Color| Color {
            a: color.a * alpha,
            ..color
        };
        let text_col = a(t.text);
        let muted = a(t.muted);
        let fs = settings.bar.tooltip_font_size;
        let gap = 8.0_f32;
        let success = a(t.success);

        let spec = self.shell.row_spec(safe);
        let header = row![
            text("NETWORK").size((fs) as f32).bold().color(text_col),
            iced::widget::space::horizontal(),
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill);
        col = spec.push(col, &mut y, header.into(), 32.0, gap);

        let stats_h = fs as f32 + 8.0;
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
        let (search_row, new_y) = crate::overlays::tooltip_common::slanted_search_bar(
            &self.search_query,
            Message::SearchChanged,
            t,
            settings.bar.control_border_width,
            alpha,
            y,
            spec,
            fs,
            tooltip_slope,
            gap,
            self.shell.opened.elapsed().as_millis() as u64,
        );
        col = col.push(search_row);
        y = new_y;

        // Process List
        let proc_h = fs as f32 + 10.0;
        let proc_gap = 2.0;
        let mut procs_col = column![].spacing(proc_gap).width(Length::Fill);
        let q = self.search_query.to_lowercase();
        let inner_w = spec.inner_w().max(10.0);
        let mut shown = 0usize;
        for p in net
            .top_procs
            .iter()
            .filter(|p| q.is_empty() || p.name.to_lowercase().contains(&q))
        {
            if shown == 10 {
                break;
            }
            shown += 1;
            let proc_row = crate::overlays::tooltip_common::proc_kill_row(
                crate::overlays::tooltip_common::truncate_proc_name(&p.name),
                p.metric.clone(),
                180.0,
                Message::KillProcess(p.pid),
                t,
                fs,
                alpha,
                inner_w,
                proc_h,
                slant_right,
                tooltip_slope,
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
