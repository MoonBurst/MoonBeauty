use iced::widget::{button, column, container, row, scrollable, text};
use iced::{Alignment, Color, Element, Length, Rectangle};
use tokio::process::Command;

use crate::libraries::config::settings::ShellSettings;
use crate::libraries::config::theme::{hex_to_color, ShellTheme};
use crate::libraries::style::shape_box::{hex_insets, themed_hex_card};
use crate::libraries::style::{
    bordered_box, close_button, inset_top_bottom, inset_x, opt_box, opt_btn, opt_btn_text, TextExt,
};

/// Every crewmate colour, in the game's own order. Used to build the tracker
/// rows and to recognise the colour names OCR reads off the screen.
const CREWMATES: [(&str, &str); 18] = [
    ("Red", "#C51111"),
    ("Blue", "#132ED1"),
    ("Green", "#117F2D"),
    ("Pink", "#ED54BA"),
    ("Orange", "#EF7D0D"),
    ("Yellow", "#F5F557"),
    ("Black", "#3F474E"),
    ("White", "#D6E0F0"),
    ("Purple", "#6B2FBB"),
    ("Brown", "#71491E"),
    ("Cyan", "#38FEDC"),
    ("Lime", "#50EF39"),
    ("Maroon", "#5F1F2E"),
    ("Rose", "#ECC0D3"),
    ("Banana", "#FFFEA7"),
    ("Gray", "#758593"),
    ("Tan", "#918877"),
    ("Coral", "#D76464"),
];

#[derive(Debug, Clone)]
pub struct CrewmateState {
    pub name: &'static str,
    pub hex: &'static str,
    pub dead: bool,
    pub safe: bool,
    pub impostor: bool,
    pub vented: bool,
    pub caught: bool,
    pub shapeshift: bool,
}

#[derive(Debug, Clone)]
pub enum AmogusMessage {
    ToggleDead(usize),
    ToggleSafe(usize),
    ToggleImpostor(usize),
    ToggleVented(usize),
    ToggleCaught(usize),
    ToggleShapeshift(usize),
    ResetAll,
    TriggerScan,
    ScanFinished(Vec<String>),
    Dismiss,
}

pub struct AmogusOverlay {
    pub crewmates: Vec<CrewmateState>,
    pub is_scanning: bool,
}

// ── Canvas Drawing for the Crewmate ──────────────────────────────
struct CrewmateCanvas {
    color: Color,
    dead: bool,
}

impl<Message> iced::widget::canvas::Program<Message> for CrewmateCanvas {
    type State = ();
    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<iced::widget::canvas::Geometry> {
        let mut frame = iced::widget::canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let c = if self.dead {
            Color::from_rgb8(100, 100, 100)
        } else {
            self.color
        };

        use iced::widget::canvas::{Path, Stroke};
        use iced::{Point, Size};

        // Backpack
        let bp = Path::rounded_rectangle(
            Point::new(0.0, h * 0.35),
            Size::new(w * 0.3, h * 0.4),
            (w * 0.1).into(),
        );
        frame.fill(&bp, Color { a: 0.8, ..c });
        frame.stroke(
            &bp,
            Stroke::default().with_color(Color::BLACK).with_width(2.0),
        );

        // Body
        let body = Path::rounded_rectangle(
            Point::new(w * 0.15, 0.0),
            Size::new(w * 0.7, h * 0.9),
            (w * 0.35).into(),
        );
        frame.fill(&body, c);
        frame.stroke(
            &body,
            Stroke::default().with_color(Color::BLACK).with_width(2.0),
        );

        // Legs
        let leg1 = Path::rounded_rectangle(
            Point::new(w * 0.22, h * 0.75),
            Size::new(w * 0.15, h * 0.25),
            (w * 0.05).into(),
        );
        let leg2 = Path::rounded_rectangle(
            Point::new(w * 0.63, h * 0.75),
            Size::new(w * 0.15, h * 0.25),
            (w * 0.05).into(),
        );
        frame.fill(&leg1, c);
        frame.stroke(
            &leg1,
            Stroke::default().with_color(Color::BLACK).with_width(2.0),
        );
        frame.fill(&leg2, c);
        frame.stroke(
            &leg2,
            Stroke::default().with_color(Color::BLACK).with_width(2.0),
        );

        // Visor
        let visor = Path::rounded_rectangle(
            Point::new(w * 0.45, h * 0.2),
            Size::new(w * 0.35, h * 0.25),
            (w * 0.1).into(),
        );
        frame.fill(&visor, Color::from_rgb8(150, 220, 240));
        frame.stroke(
            &visor,
            Stroke::default().with_color(Color::BLACK).with_width(2.0),
        );

        // X eyes if dead
        if self.dead {
            let x1 = Path::line(Point::new(w * 0.5, h * 0.25), Point::new(w * 0.65, h * 0.4));
            let x2 = Path::line(Point::new(w * 0.65, h * 0.25), Point::new(w * 0.5, h * 0.4));
            let strk = Stroke::default().with_color(Color::BLACK).with_width(3.0);
            frame.stroke(&x1, strk);
            frame.stroke(&x2, strk);
        }

        vec![frame.into_geometry()]
    }
}

/// The colour names the OCR text mentions, in tracker order.
///
/// OCR hands back free text, so the unit is a whole word: `Cyan's` matches
/// Cyan, a misspelling such as `DlacK` matches nothing, and repeats collapse
/// to one entry.
fn colors_in_text(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for word in text.split(|c: char| !c.is_ascii_alphabetic()) {
        if word.len() < 3 {
            continue;
        }
        let Some((name, _)) = CREWMATES
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(word))
        else {
            continue;
        };
        if !found.iter().any(|f| f == name) {
            found.push((*name).to_string());
        }
    }
    found
}

impl Default for AmogusOverlay {
    fn default() -> Self {
        Self::new()
    }
}

impl AmogusOverlay {
    pub fn new() -> Self {
        let crewmates = CREWMATES
            .into_iter()
            .map(|(name, hex)| CrewmateState {
                name,
                hex,
                dead: false,
                safe: false,
                impostor: false,
                vented: false,
                caught: false,
                shapeshift: false,
            })
            .collect();

        Self {
            crewmates,
            is_scanning: false,
        }
    }

    pub fn update(&mut self, message: AmogusMessage) {
        match message {
            AmogusMessage::ToggleDead(idx) => {
                if let Some(c) = self.crewmates.get_mut(idx) {
                    c.dead = !c.dead;
                }
            }
            AmogusMessage::ToggleSafe(idx) => {
                if let Some(c) = self.crewmates.get_mut(idx) {
                    c.safe = !c.safe;
                    if c.safe {
                        c.impostor = false;
                        c.vented = false;
                    }
                }
            }
            AmogusMessage::ToggleImpostor(idx) => {
                if let Some(c) = self.crewmates.get_mut(idx) {
                    c.impostor = !c.impostor;
                    if c.impostor {
                        c.safe = false;
                    }
                }
            }
            AmogusMessage::ToggleVented(idx) => {
                if let Some(c) = self.crewmates.get_mut(idx) {
                    c.vented = !c.vented;
                }
            }
            AmogusMessage::ToggleCaught(idx) => {
                if let Some(c) = self.crewmates.get_mut(idx) {
                    c.caught = !c.caught;
                }
            }
            AmogusMessage::ToggleShapeshift(idx) => {
                if let Some(c) = self.crewmates.get_mut(idx) {
                    c.shapeshift = !c.shapeshift;
                }
            }
            AmogusMessage::ResetAll => {
                for c in &mut self.crewmates {
                    c.dead = false;
                    c.safe = false;
                    c.impostor = false;
                    c.vented = false;
                }
            }
            AmogusMessage::ScanFinished(active_colors) => {
                self.is_scanning = false;
                // An empty result means the screenshot or OCR produced nothing
                // readable, which says nothing about who is still in the game.
                // Leave the board as it is instead of graying every crewmate
                // out; a real scan always finds at least one colour.
                if active_colors.is_empty() {
                    return;
                }
                for c in &mut self.crewmates {
                    if !active_colors.iter().any(|s| s.eq_ignore_ascii_case(c.name)) {
                        c.dead = true;
                    }
                }
            }
            AmogusMessage::TriggerScan => {
                self.is_scanning = true;
            }
            AmogusMessage::Dismiss => {}
        }
    }

    /// Screenshot the game's output and OCR the colour names written on it.
    ///
    /// The tracker blanks itself for the length of `is_scanning` (see `view`),
    /// so this waits for that frame to reach the compositor first: a capture
    /// taken while the board is on screen photographs the board, and its own
    /// labels name every crewmate. `output` pins the picture to one monitor so
    /// text from the others cannot pass for a colour in the game.
    ///
    /// The caller keeps the colours found here and marks every other crewmate
    /// dead, so this returns exactly the names it could read. Any failure — no
    /// grim, no tesseract, an unreadable frame — yields an empty list, which
    /// leaves the tracker untouched.
    pub async fn run_scan(output: Option<String>) -> Vec<String> {
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;

        // Resolve both tools up front: without tesseract the screenshot would
        // be pointless, and the unit's PATH decides where each one lives.
        let Some(grim_bin) =
            crate::libraries::process::find_bin("grim", &["/run/current-system/sw/bin/grim"])
        else {
            return Vec::new();
        };
        let Some(tesseract_bin) = crate::libraries::process::find_bin(
            "tesseract",
            &["/run/current-system/sw/bin/tesseract"],
        ) else {
            return Vec::new();
        };

        let shot = crate::libraries::process::mbs_unique_tmp("amogus-scan", "png");
        let mut grim = Command::new(grim_bin);
        if let Some(output) = output.as_deref() {
            grim.arg("-o").arg(output);
        }
        let grabbed = grim
            .arg(&shot)
            .status()
            .await
            .map(|s| s.success())
            .unwrap_or(false);
        if !grabbed {
            let _ = std::fs::remove_file(&shot);
            return Vec::new();
        }

        // `--psm 11` is tesseract's sparse-text mode: the names sit in a grid
        // with no paragraph structure, which the default layout analysis mangles.
        let ocr = Command::new(&tesseract_bin)
            .arg(&shot)
            .args(["-", "--psm", "11"])
            .output()
            .await;
        let _ = std::fs::remove_file(&shot);

        let Ok(ocr) = ocr else {
            return Vec::new();
        };
        if !ocr.status.success() {
            return Vec::new();
        }

        colors_in_text(&String::from_utf8_lossy(&ocr.stdout))
    }

    pub fn view<'a>(
        &'a self,
        theme: &'a ShellTheme,
        settings: &'a ShellSettings,
    ) -> Element<'a, AmogusMessage> {
        // A scan photographs the screen, so the board must not be part of the
        // picture: every colour is printed on it, and OCR would read the whole
        // board back as still alive. The layer surface clears transparent, so
        // an empty view leaves the game visible for the capture.
        if self.is_scanning {
            return iced::widget::container("")
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
        }

        let (win_w, win_h) = settings.get_window_size("amogus", 840, 850);

        let cut_f = theme.overlay_cut;
        let angle_deg = theme.overlay_angle;
        let pad_top = 20.0_f32;
        let pad_bottom = 20.0_f32;
        let (header_inset, body_inset, footer_inset) = hex_insets(cut_f, angle_deg, win_w, win_h);

        let fs = theme.font_size_overlay as f32;
        let name_fs = fs * 0.85;
        let btn_fs = fs * 0.72;
        let footer_fs = fs * 0.75;

        let per_row = 6;
        let gap = 12.0;

        let mut grid_col = column![].spacing(gap);

        for chunk in self.crewmates.chunks(per_row) {
            let mut grid_row = row![].spacing(gap).align_y(iced::alignment::Vertical::Top);
            let mut actual_count = 0;

            for (idx_offset, c) in chunk.iter().enumerate() {
                let actual_idx = self
                    .crewmates
                    .iter()
                    .position(|x| x.name == c.name)
                    .unwrap_or(idx_offset);
                let col = if c.dead {
                    theme.muted
                } else if c.impostor {
                    theme.danger
                } else if c.safe {
                    theme.success
                } else {
                    theme.text
                };

                let sub_btn = |label: &'static str,
                               active: bool,
                               color: Color,
                               msg: AmogusMessage|
                 -> Element<'a, AmogusMessage> {
                    button(
                        text(label)
                            .size(btn_fs)
                            .color(if active { Color::BLACK } else { color })
                            .align_x(Alignment::Center)
                            .width(Length::Fill),
                    )
                    .on_press(msg)
                    .padding([4.0 * theme.scale, 2.0 * theme.scale])
                    .width(Length::Fill)
                    .height(Length::Fixed(26.0 * theme.scale))
                    .style(opt_btn(
                        if active {
                            Some(color)
                        } else {
                            Some(theme.surface_alt)
                        },
                        if active { color } else { theme.border },
                        1.0,
                        3.0,
                    ))
                    .into()
                };

                let canvas = iced::widget::canvas::Canvas::new(CrewmateCanvas {
                    color: hex_to_color(c.hex),
                    dead: c.dead,
                })
                .width(Length::Fixed(60.0 * theme.scale))
                .height(Length::Fixed(60.0 * theme.scale));

                let bean_clickable = iced::widget::MouseArea::new(canvas)
                    .on_press(AmogusMessage::ToggleDead(actual_idx));

                // Explicitly lock the stack size to 60x60 so it doesn't collapse
                let mut bean_stack = iced::widget::Stack::new()
                    .width(Length::Fixed(60.0 * theme.scale))
                    .height(Length::Fixed(60.0 * theme.scale))
                    .push(bean_clickable);

                let badge_fs = fs * 0.8;
                let mut badge_col = column![]
                    .spacing(2.0 * theme.scale)
                    .align_x(iced::alignment::Horizontal::Right);
                let mut has_badges = false;
                if c.safe {
                    badge_col =
                        badge_col.push(text("SAFE").size(badge_fs).bold().color(theme.success));
                    has_badges = true;
                }
                if c.impostor {
                    badge_col =
                        badge_col.push(text("IMP").size(badge_fs).bold().color(theme.danger));
                    has_badges = true;
                }
                if c.caught {
                    badge_col =
                        badge_col.push(text("CAUGHT").size(badge_fs).bold().color(theme.success));
                    has_badges = true;
                }
                if c.vented {
                    badge_col =
                        badge_col.push(text("VENT").size(badge_fs).bold().color(theme.muted));
                    has_badges = true;
                }
                if c.shapeshift {
                    badge_col =
                        badge_col.push(text("SS").size(badge_fs).bold().color(theme.danger));
                    has_badges = true;
                }

                if has_badges {
                    let badge_box = container(badge_col)
                        .padding([2.0 * theme.scale, 4.0 * theme.scale])
                        .style(bordered_box(theme.background, theme.text, 1.0, 4.0));

                    bean_stack = bean_stack.push(
                        container(badge_box)
                            .width(Length::Fixed(60.0 * theme.scale))
                            .height(Length::Fixed(60.0 * theme.scale))
                            .align_x(iced::alignment::Horizontal::Right)
                            .align_y(iced::alignment::Vertical::Top)
                            .padding(4.0 * theme.scale),
                    );
                }

                let tile_bg = if c.dead {
                    Some(theme.background)
                } else if c.impostor {
                    Some(theme.surface_alt)
                } else {
                    None
                };

                let tile_border = if c.safe {
                    theme.success
                } else if c.impostor {
                    theme.danger
                } else if c.vented {
                    theme.muted
                } else if c.shapeshift {
                    theme.danger
                } else if c.caught {
                    theme.success
                } else {
                    theme.border
                };

                let tile_border_w = if c.safe || c.impostor || c.vented || c.shapeshift || c.caught
                {
                    theme.control_border_width
                } else {
                    1.0
                };

                // CRITICAL FIX: .width(Length::Fill) on the column forces it to take the tile's width
                let card_item = column![
                    container(bean_stack).padding(iced::Padding {
                        top: 0.0,
                        right: 0.0,
                        bottom: 4.0,
                        left: 0.0
                    }),
                    container(
                        text(c.name)
                            .size(name_fs)
                            .bold()
                            .color(col)
                            .align_x(Alignment::Center)
                    )
                    .width(Length::Fill)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 0.0,
                        bottom: 8.0,
                        left: 0.0
                    }),
                    row![
                        sub_btn(
                            "Safe",
                            c.safe,
                            theme.success,
                            AmogusMessage::ToggleSafe(actual_idx)
                        ),
                        sub_btn(
                            "Caught",
                            c.caught,
                            theme.success,
                            AmogusMessage::ToggleCaught(actual_idx)
                        ),
                    ]
                    .spacing(4.0 * theme.scale)
                    .width(Length::Fill),
                    row![
                        sub_btn(
                            "Vented",
                            c.vented,
                            theme.muted,
                            AmogusMessage::ToggleVented(actual_idx)
                        ),
                        sub_btn(
                            "Viper",
                            c.impostor,
                            theme.danger,
                            AmogusMessage::ToggleImpostor(actual_idx)
                        ),
                    ]
                    .spacing(4.0 * theme.scale)
                    .width(Length::Fill),
                    row![sub_btn(
                        "Shapeshift",
                        c.shapeshift,
                        theme.danger,
                        AmogusMessage::ToggleShapeshift(actual_idx)
                    ),]
                    .spacing(4.0 * theme.scale)
                    .width(Length::Fill),
                ]
                .spacing(4.0 * theme.scale)
                .align_x(Alignment::Center)
                .width(Length::Fill);

                let tile_btn = container(card_item)
                    .padding([8.0 * theme.scale, 4.0 * theme.scale])
                    .width(Length::FillPortion(1))
                    .height(Length::Fixed(245.0 * theme.scale))
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Center)
                    .style(opt_box(tile_bg, tile_border, tile_border_w, 6.0));

                grid_row = grid_row.push(tile_btn);
                actual_count += 1;
            }

            for _ in actual_count..per_row {
                grid_row = grid_row.push(
                    container(text(""))
                        .width(Length::FillPortion(1))
                        .height(Length::Fixed(245.0 * theme.scale)),
                );
            }
            grid_col = grid_col.push(grid_row);
        }

        let reset_btn = button(text("↺ Reset").size(fs * 0.85).color(theme.warning))
            .on_press(AmogusMessage::ResetAll)
            .padding([6.0 * theme.scale, 12.0 * theme.scale])
            .style(opt_btn_text(
                Some(theme.surface_alt),
                theme.warning,
                1.0,
                4.0,
                theme.warning,
            ));

        // The whole view is blanked while `is_scanning` (see above), so this
        // label is never on screen during a scan and needs no second state.
        let scan_btn = button(text("Scan").size(fs * 0.85).color(theme.success))
            .on_press(AmogusMessage::TriggerScan)
            .padding([6.0 * theme.scale, 12.0 * theme.scale])
            .style(opt_btn_text(
                Some(theme.surface_alt),
                theme.success,
                1.0,
                4.0,
                theme.success,
            ));

        let header_row = container(
            row![
                text("AMONG US TRACKER").size(fs).bold().color(theme.text),
                iced::widget::space::horizontal(),
                scan_btn,
                reset_btn,
                // The tracker never takes the keyboard, so Escape cannot reach
                // it: this is the way out, next to the IPC toggle.
                close_button(
                    AmogusMessage::Dismiss,
                    fs,
                    [4.0 * theme.scale, 10.0 * theme.scale],
                    theme.danger,
                ),
            ]
            .spacing(8.0 * theme.scale)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(inset_x(header_inset));

        let grid_container = container(scrollable(grid_col).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(inset_x(body_inset));

        let footer_row = container(
            text("Click sprite to toggle Dead  •  Safe  •  Caught  •  Vented  •  Viper  •  Shapeshift")
                .size(footer_fs)
                .color(theme.text)
                .align_x(Alignment::Center)
        )
        .width(Length::Fill)
        .padding(inset_x(footer_inset));

        themed_hex_card(
            win_w,
            win_h,
            cut_f,
            angle_deg,
            theme,
            column![header_row, grid_container, footer_row]
                .spacing(14.0 * theme.scale)
                .padding(inset_top_bottom(pad_top, pad_bottom)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_read_as_whole_words() {
        let text = "DlacK\nCyan's name was suggested\nRed vented\nred\nLime";
        assert_eq!(
            colors_in_text(text),
            vec!["Cyan".to_string(), "Red".to_string(), "Lime".to_string()]
        );
    }

    #[test]
    fn unreadable_text_finds_no_colours() {
        assert!(colors_in_text(
            "!l l| 0Q
DlacK
-18% AV"
        )
        .is_empty());
    }

    #[test]
    fn an_empty_scan_leaves_the_board_alone() {
        let mut tracker = AmogusOverlay::new();
        tracker.update(AmogusMessage::ScanFinished(Vec::new()));
        assert!(!tracker.is_scanning);
        assert!(tracker.crewmates.iter().all(|c| !c.dead));
    }

    #[test]
    fn a_scan_marks_every_unread_colour_dead() {
        let mut tracker = AmogusOverlay::new();
        tracker.update(AmogusMessage::ScanFinished(vec!["Red".to_string()]));
        assert!(!tracker.is_scanning);
        for c in &tracker.crewmates {
            assert_eq!(!c.dead, c.name == "Red", "{} dead state", c.name);
        }
    }
}
