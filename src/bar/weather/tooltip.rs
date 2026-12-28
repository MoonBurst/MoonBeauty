use iced::widget::text_input;
use iced::widget::{column, container, mouse_area, row, text};
use iced::{Alignment, Color, Element, Length, Padding, Task};

use crate::bar::weather::client::{WeatherAlert, WeatherData};
use crate::bar::weather::geocode::{self, Place};
use crate::bar::weather::WeatherBackend;
use crate::libraries::config::theme::ShellTheme;
use crate::libraries::config::ShellSettings;
use crate::libraries::style::{bare_input, header_h, inset_y, small_fs, TextExt, GAP, V_PAD};

use crate::overlays::tooltip_common::InBarTooltipConfig;
pub use crate::overlays::tooltip_common::SlantedRowSpec;
use crate::overlays::tooltip_common::{header_row, shaped_bubble};
use crate::overlays::tooltip_engine::TooltipShell;

const AUTO_MS: u128 = 20_000;

/// Forecast rows the body shows. The height is opened for exactly this many,
/// so more rows would be cut off at the bottom.
const MAX_LINES: usize = 10;

/// The address box, so Enter and a click reach the same field.
const ADDRESS_ID: &str = "weather-address";

/// How long typing has to pause before a suggestion request goes out.
const SUGGEST_DELAY: std::time::Duration = std::time::Duration::from_millis(450);
/// Suggestion rows the panel offers at most.
const MAX_SUGGESTIONS: usize = 4;
/// Focus attempts for a field that was just created by the frame before.
const FOCUS_TRIES: u8 = 8;

/// Height of one forecast row, and of the header above them.
fn cell_h(fs: u16) -> f32 {
    fs as f32 + 12.0
}

const ADDR_HINT: &str = "Up/Down to choose. Enter to go.";
const FORECAST_LABEL: &str = "Forecast";

/// Height the dropdown needs for `lines` forecast rows, or for the address box
/// when there is no forecast.
///
/// The body is opened at this height and never grows, so the function measures
/// the same rows the view draws: a row that does not fit here is a row the user
/// cannot read.
pub fn dropdown_height(settings: &ShellSettings, lines: usize) -> u32 {
    let fs = settings.bar.tooltip_font_size;
    let rows = if lines == 0 {
        // What happened (up to two lines), the field, two suggestion boxes,
        // the hint, and the two lines of small print.
        let configured_w = settings
            .tooltip
            .tooltip_sizes
            .get("weather")
            .map(|size| size.0)
            .unwrap_or(settings.tooltip.tooltip_width_px) as f32;
        let width = if settings.tooltip.tooltip_sizes.contains_key("weather") {
            configured_w
        } else {
            configured_w * 1.2
        };
        let hint_h = addr_hint_row_h((width - 32.0).max(10.0), fs, true);
        header_h(fs)
            + cell_h(fs) * 2.0
            + (cell_h(fs) + 6.0)
            + (cell_h(fs) + 6.0) * 2.0
            + hint_h
            + crate::libraries::style::line_h(small_fs(fs) as f32, 2)
            + GAP * 7.0
    } else {
        let n = lines.min(MAX_LINES);
        header_h(fs)
            + GAP
            + cell_h(fs) * n as f32
            + 2.0 * (n.saturating_sub(1)) as f32
            + GAP
            + cell_h(fs)
    };
    (rows + V_PAD * 2.0).ceil() as u32
}

/// Characters of `size` px text that fit one line `w` px wide.
///
/// The default font's average glyph is about half the size. The estimate leans
/// wide, so a row is given more height than it needs rather than less.
fn chars_per_line(w: f32, size: f32) -> usize {
    (w / (size * 0.55)).floor().max(8.0) as usize
}

/// How many lines `s` wraps into at `per_line` characters a line.
fn wrapped_lines(s: &str, per_line: usize) -> usize {
    let mut lines = 1;
    let mut used = 0;
    for word in s.split_whitespace() {
        let len = word.chars().count();
        if used > 0 && used + 1 + len <= per_line {
            used += 1 + len;
            continue;
        }
        if used > 0 {
            lines += 1;
        }
        used = len;
        // A word longer than a whole line breaks inside itself.
        while used > per_line {
            lines += 1;
            used -= per_line;
        }
    }
    lines
}

/// Height of the address hint row. One line keeps the old cell height; extra
/// wrapped lines add their real line height so the small print below is not
/// overlapped when the tooltip is narrow or the font is large.
fn addr_hint_row_h(inner_w: f32, fs: u16, has_forecast: bool) -> f32 {
    let size = (fs.saturating_sub(2).max(9)) as f32;
    let forecast_w = if has_forecast {
        FORECAST_LABEL.chars().count() as f32 * (size * 0.65)
    } else {
        0.0
    };
    let avail = (inner_w - forecast_w).max(60.0);
    let lines = wrapped_lines(ADDR_HINT, chars_per_line(avail, size));
    cell_h(fs) + crate::libraries::style::line_h(size, lines.saturating_sub(1))
}

/// One line of explanation, wrapped to the body's own width instead of running
/// past its leaning edge.
fn explain<'a>(
    spec: SlantedRowSpec,
    col: iced::widget::Column<'a, Message>,
    y: &mut f32,
    s: &str,
    size: f32,
    color: Color,
) -> iced::widget::Column<'a, Message> {
    let lines = wrapped_lines(s, chars_per_line(spec.inner_w(), size));
    let row_h = crate::libraries::style::line_h(size, lines);
    let el = row![text(s.to_string())
        .size(size)
        .color(color)
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)]
    .width(Length::Fill)
    .into();
    // The column spaces its rows by `GAP`, so `y` has to advance by the same
    // amount or the rows below slide left of the body.
    spec.push(col, y, el, row_h, GAP)
}

#[derive(Debug, Clone)]
pub enum Message {
    Tick,
    Loaded(Result<WeatherData, String>),
    Dismiss,
    /// A press on a bar module under this dropdown's surface.
    CapsulePress(String),
    /// Open the address box from the forecast, with no failure to explain.
    OpenAddr,
    /// Leave the address box and go back to the forecast.
    CloseAddr,
    AddressChanged(String),
    /// Text typed into the field by the bar's key subscription, when the field
    /// itself does not hold the keyboard.
    AddressTyped(String),
    AddressBackspace,
    AddressSubmit,
    /// Move the suggestion highlight down or up.
    SelectSuggestionNext,
    SelectSuggestionPrev,
    /// The typing pause is over: ask for suggestions for this typing round.
    SuggestDue(u64),
    /// Suggestions came back for typing round `u64`.
    Suggestions(u64, Result<Vec<Place>, String>),
    /// A suggestion was picked: use it without another lookup.
    PickPlace(Place),
    /// The address lookup came back.
    Located(Result<Place, String>),
}

pub struct App {
    pub shell: TooltipShell,
    weather: Option<WeatherData>,
    /// Why the last fetch failed, kept so the dropdown can say it out loud.
    error: Option<String>,
    fetched: bool,
    /// The address box is up instead of the forecast.
    addr_open: bool,
    /// What the user typed.
    address: String,
    /// A lookup is on its way.
    searching: bool,
    /// What the last lookup did, in the user's words.
    note: Option<String>,
    /// A lookup or a settings write that failed.
    addr_error: Option<String>,
    /// The place the weather uses now.
    saved: Option<(f64, f64)>,
    /// Places that match the typed text, best first.
    suggestions: Vec<Place>,
    /// Highlighted suggestion, when the user moved through the list.
    selected_suggestion: Option<usize>,
    /// Counting of typing rounds: a reply for an older round is dropped, so
    /// the list always belongs to the text in the box.
    typing_round: u64,
    /// Focus attempts left for the field, once the box has just opened.
    focus_left: u8,
}

impl App {
    pub fn new_in_bar(cfg: &InBarTooltipConfig) -> (Self, Task<Message>) {
        let shell = TooltipShell::from_config(cfg, 0, 0);
        let saved = match (
            shell.settings.bar.weather_latitude,
            shell.settings.bar.weather_longitude,
        ) {
            (Some(lat), Some(lon)) => Some((lat, lon)),
            _ => None,
        };
        let app = Self {
            shell,
            weather: None,
            error: None,
            fetched: false,
            addr_open: false,
            address: String::new(),
            searching: false,
            note: None,
            addr_error: None,
            saved,
            suggestions: Vec::new(),
            selected_suggestion: None,
            typing_round: 0,
            focus_left: 0,
        };
        let task = Task::perform(WeatherBackend::fetch(), Message::Loaded);
        (
            app,
            Task::batch(vec![task, TooltipShell::sleep_tick(8, Message::Tick)]),
        )
    }

    /// Whether the address box is up, and the bar should send its keys here.
    pub fn address_open(&self) -> bool {
        self.addr_open
    }

    /// Show the address box and put the cursor in it.
    fn open_address(&mut self) -> Task<Message> {
        self.addr_open = true;
        self.note = None;
        self.addr_error = None;
        self.suggestions.clear();
        self.selected_suggestion = None;
        self.typing_round += 1;
        // The field is created by this same frame, so the first focus may run
        // before it exists. The ticks below try again while it takes hold.
        self.focus_left = FOCUS_TRIES;
        self.shell.touch();
        iced::widget::operation::focus(ADDRESS_ID)
    }

    /// The text in the box changed: ask for suggestions once typing pauses.
    fn type_address(&mut self, text: String) -> Task<Message> {
        self.address = text;
        self.shell.touch();
        // The old list belongs to text that is no longer there.
        self.suggestions.clear();
        self.selected_suggestion = None;
        self.typing_round += 1;
        let round = self.typing_round;
        if self.address.trim().chars().count() < 3 {
            return Task::none();
        }
        // Wait for a pause in the typing, so one word is one request: the
        // address service allows one a second.
        Task::perform(
            async move { tokio::time::sleep(SUGGEST_DELAY).await },
            move |_| Message::SuggestDue(round),
        )
    }

    /// Move the suggestion highlight with wrap-around; starts at the first
    /// item on Down and the last on Up.
    fn step_suggestion(&mut self, forward: bool) -> Task<Message> {
        let len = self.suggestions.len().min(MAX_SUGGESTIONS);
        if len == 0 {
            return Task::none();
        }
        let next = match (self.selected_suggestion, forward) {
            (None, true) => 0,
            (None, false) => len - 1,
            (Some(i), true) => (i + 1) % len,
            (Some(i), false) => (i + len - 1) % len,
        };
        self.selected_suggestion = Some(next);
        self.shell.touch();
        Task::none()
    }

    /// Write the place into the settings and fetch its weather.
    fn set_location(&mut self, place: Place) -> Task<Message> {
        let lat = (place.lat * 10_000.0).round() / 10_000.0;
        let lon = (place.lon * 10_000.0).round() / 10_000.0;
        let mut settings = ShellSettings::load();
        settings.bar.weather_latitude = Some(lat);
        settings.bar.weather_longitude = Some(lon);
        match settings.save() {
            Ok(()) => {
                self.saved = Some((lat, lon));
                // The row wraps the whole label, so the place is named in full.
                self.note = Some(format!("Saved {}.", place.label));
                self.addr_error = None;
                Task::perform(WeatherBackend::fetch(), Message::Loaded)
            }
            Err(e) => {
                self.addr_error = Some(format!("Could not save settings: {e}"));
                Task::none()
            }
        }
    }

    pub fn update(&mut self, m: Message) -> Task<Message> {
        match m {
            Message::Tick => {
                // Keep trying to put the cursor in a field that was created by
                // the frame before the first focus ran.
                let mut tasks = Vec::new();
                if self.focus_left > 0 && self.addr_open {
                    self.focus_left -= 1;
                    tasks.push(iced::widget::operation::focus(ADDRESS_ID));
                }
                // The address box stays up until the user is done with it: a
                // form that closes while you type is no form.
                if let Some(next_ms) = self.shell.step_tick(AUTO_MS, !self.addr_open, None) {
                    tasks.push(TooltipShell::sleep_tick(next_ms, Message::Tick));
                }
                if !tasks.is_empty() {
                    return Task::batch(tasks);
                }
            }
            Message::Loaded(w) => {
                self.fetched = true;
                match w {
                    Ok(data) => {
                        self.weather = Some(data);
                        self.error = None;
                    }
                    Err(e) => {
                        self.weather = None;
                        self.error = Some(e);
                        // The place is still saved (the credit row says which),
                        // but the confirmation no longer explains the screen.
                        self.note = None;
                        // A failed fetch is the moment to offer the address box.
                        if !self.addr_open {
                            return self.open_address();
                        }
                    }
                }
            }
            Message::Dismiss => return self.shell.dismiss_or_reopen(Message::Tick),
            Message::OpenAddr => return self.open_address(),
            Message::CloseAddr => {
                self.addr_open = false;
                self.selected_suggestion = None;
            }
            Message::AddressChanged(s) => return self.type_address(s),
            // The field is rebuilt from the new text anyway, so the old one is
            // moved out instead of copied on every key.
            Message::AddressTyped(s) => {
                self.address.push_str(&s);
                let next = std::mem::take(&mut self.address);
                return self.type_address(next);
            }
            Message::AddressBackspace => {
                self.address.pop();
                let next = std::mem::take(&mut self.address);
                return self.type_address(next);
            }
            Message::SelectSuggestionNext => return self.step_suggestion(true),
            Message::SelectSuggestionPrev => return self.step_suggestion(false),
            Message::SuggestDue(round) => {
                if round != self.typing_round {
                    return Task::none();
                }
                let query = self.address.trim().to_string();
                if query.chars().count() < 3 {
                    return Task::none();
                }
                return Task::perform(geocode::suggest(query), move |result| {
                    Message::Suggestions(round, result)
                });
            }
            Message::Suggestions(round, result) => {
                // A reply for an older typing round says nothing about the text
                // in the box now.
                if round != self.typing_round {
                    return Task::none();
                }
                match result {
                    Ok(places) => {
                        self.suggestions = places;
                        self.selected_suggestion = None;
                        if !self.suggestions.is_empty() {
                            self.shell.touch();
                        }
                    }
                    // A failed suggestion is not worth a line of its own: the
                    // user can still press Enter, and that failure is shown.
                    Err(_) => {
                        self.suggestions.clear();
                        self.selected_suggestion = None;
                    }
                }
            }
            Message::PickPlace(place) => {
                self.address = place.label.clone();
                self.suggestions.clear();
                self.selected_suggestion = None;
                self.typing_round += 1;
                self.shell.touch();
                return self.set_location(place);
            }
            Message::AddressSubmit => {
                if let Some(place) = self
                    .selected_suggestion
                    .and_then(|i| self.suggestions.get(i))
                    .cloned()
                {
                    return self.update(Message::PickPlace(place));
                }
                let query = self.address.trim().to_string();
                if query.is_empty() {
                    self.addr_error = Some("Type an address or a place.".into());
                    return Task::none();
                }
                self.suggestions.clear();
                self.selected_suggestion = None;
                self.typing_round += 1;
                self.searching = true;
                self.addr_error = None;
                self.note = None;
                self.shell.touch();
                return Task::perform(geocode::lookup(query), Message::Located);
            }
            Message::Located(result) => {
                self.searching = false;
                match result {
                    Ok(place) => return self.set_location(place),
                    Err(e) => self.addr_error = Some(e),
                }
            }
            // The bar shell decides what a press under the dropdown opens.
            Message::CapsulePress(_) => {}
        }
        Task::none()
    }

    pub fn view(&self) -> Element<'_, Message> {
        self.shell.draw(
            |anim| self.build_content(&self.shell.theme, &self.shell.settings, anim.opacity),
            Message::Dismiss,
            Message::CapsulePress,
        )
    }

    /// The address box, what it did, and the place the weather uses.
    fn addr_panel<'a>(
        &'a self,
        mut col: iced::widget::Column<'a, Message>,
        y: &mut f32,
        spec: SlantedRowSpec,
        fs: u16,
        _settings: &ShellSettings,
        t: &ShellTheme,
        alpha: f32,
    ) -> iced::widget::Column<'a, Message> {
        let a = crate::libraries::style::fade(alpha);
        let text_col = a(t.text);
        let warning = a(t.warning);
        let muted = a(t.muted);
        let focus = a(t.focus);
        let low = small_fs(fs) as f32;
        let hint_h = addr_hint_row_h(spec.inner_w(), fs, self.weather.is_some());
        // The rows have to stay inside the body: the height was measured for
        // two lines of explanation, and a dragged size can be shorter still.
        let room = self.shell.h as f32 - V_PAD * 2.0;

        // What the last lookup did, or what the user should do now.
        let (line, line_col) = if self.searching {
            ("Looking up the address…".to_string(), muted)
        } else if let Some(err) = &self.addr_error {
            (err.clone(), warning)
        } else if let Some(note) = &self.note {
            (note.clone(), text_col)
        } else if let Some(err) = &self.error {
            (format!("Weather unavailable: {err}"), warning)
        } else {
            ("Type where you are.".to_string(), text_col)
        };
        col = explain(spec, col, y, &line, fs as f32, line_col);

        // The field: the same parallelogram and bare input the program search
        // uses, so the text follows the bar's palette instead of iced's own.
        // Enter searches; the dropdown holds the keyboard, so typing lands here.
        let field_h = header_h(fs);
        // The field and the list under it are boxes in the module's own shape,
        // like the capsule and the body they sit in.
        let bubble = self.shell.bubbles();
        let input = text_input("Address or place", &self.address)
            .id(ADDRESS_ID)
            .on_input(Message::AddressChanged)
            .on_submit(Message::AddressSubmit)
            .size((fs.saturating_sub(2).max(9)) as f32)
            .padding(Padding {
                top: 4.0,
                bottom: 4.0,
                left: 0.0,
                right: 0.0,
            })
            .width(Length::Fill)
            .style(bare_input(muted, text_col, focus));
        let inner_w = spec.inner_w();
        let field = shaped_bubble(
            bubble,
            a(t.surface_alt),
            text_col,
            inner_w,
            field_h,
            8.0,
            input,
        );
        col = spec.push(col, y, field, field_h, GAP);

        // What the address service offers for the text so far. Each option is
        // drawn in the field's own box so the list reads as part of the form,
        // and a press sets that place without a second lookup.
        let sug_size = (fs.saturating_sub(1).max(9)) as f32;
        // Room the hint and the small print still need, so the list can never
        // push them out of the body.
        let reserve = hint_h + GAP + crate::libraries::style::line_h(low, 2) + GAP * 2.0;
        let box_w = spec.inner_w();
        let line_h = crate::libraries::style::line_h(sug_size, 1);
        for (idx, place) in self.suggestions.iter().take(MAX_SUGGESTIONS).enumerate() {
            let selected = self.selected_suggestion == Some(idx);
            // A slanted box loses width on both sides as it gets taller, so the
            // padding decides the wrapped height and the height decides the
            // padding. Two rounds settle it, and the text always has a line of
            // its own to sit on.
            let mut box_h = line_h + 10.0;
            let mut pad_x = bubble.pad(box_h) + 10.0;
            for _ in 0..2 {
                let per_line = chars_per_line((box_w - 2.0 * pad_x).max(60.0), sug_size);
                box_h = line_h * wrapped_lines(&place.label, per_line) as f32 + 10.0;
                pad_x = bubble.pad(box_h) + 10.0;
            }
            if *y + box_h + reserve > room {
                break;
            }
            let label = text(place.label.clone())
                .size(sug_size)
                .color(if selected { focus } else { text_col })
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph);
            let face = shaped_bubble(
                bubble,
                a(t.surface_alt),
                if selected { focus } else { text_col },
                box_w,
                box_h,
                10.0,
                label,
            );
            let el: Element<'a, Message> = mouse_area(face)
                .on_press(Message::PickPlace(place.clone()))
                .into();
            col = spec.push(col, y, el, box_h, GAP);
        }

        // How to use it, and the way back to the forecast.
        let hint_size = (fs.saturating_sub(2).max(9)) as f32;
        let mut hint = row![
            text(ADDR_HINT)
                .size(hint_size)
                .color(muted)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            iced::widget::space::horizontal(),
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill);
        if self.weather.is_some() {
            hint = hint.push(
                mouse_area(text(FORECAST_LABEL).size(hint_size).color(text_col))
                    .on_press(Message::CloseAddr),
            );
        }
        col = spec.push(col, y, hint.into(), hint_h, GAP);

        let uses = match &self.saved {
            Some((lat, lon)) => format!("Weather uses {lat:.2}, {lon:.2}."),
            None => "Weather uses an automatic location.".to_string(),
        };
        // Small print, dropped whole when the body has no room for it: a line
        // half outside the edge reads worse than a line that is not there. The
        // map's credit goes first, because the data is used either way.
        let osm = "Address data © OpenStreetMap contributors";
        let line_h = crate::libraries::style::line_h(low, 1);
        if *y + line_h * 2.0 + GAP * 2.0 <= room {
            col = explain(spec, col, y, &uses, low, muted);
        }
        if *y + line_h + GAP <= room {
            col = explain(spec, col, y, osm, low, muted);
        }
        col
    }

    /// The row that opens the address box. Both states of the panel draw it,
    /// so it is built in one place.
    fn address_row<'a>(&self, text_col: Color, fs: u16) -> Element<'a, Message> {
        let btn = mouse_area(
            text("⌖ Set location by address")
                .size((fs.saturating_sub(1).max(9)) as f32)
                .color(text_col),
        )
        .on_press(Message::OpenAddr);
        row![btn]
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into()
    }

    fn build_content<'a>(
        &'a self,
        t: &ShellTheme,
        settings: &ShellSettings,
        alpha: f32,
    ) -> Element<'a, Message> {
        let a = crate::libraries::style::fade(alpha);
        let text_col = a(t.text);
        let danger = a(t.danger);
        let warning = a(t.warning);

        let fs = settings.bar.tooltip_font_size;
        let spec = self.shell.row_spec(16.0);
        let vpad = crate::libraries::style::V_PAD;
        let gap = crate::libraries::style::GAP;

        let mut y = vpad;
        let mut col = column![].spacing(gap).width(Length::Fill);

        // Header
        let header_h = header_h(fs);
        let title = match &self.weather.as_ref().map(|w| &w.alert) {
            Some(WeatherAlert::Danger(_)) => "DANGER",
            Some(WeatherAlert::Upcoming(_)) => "WARNING",
            _ => "LOCAL WEATHER",
        };
        let title_col =
            if let Some(WeatherAlert::Danger(_)) = self.weather.as_ref().map(|w| &w.alert) {
                danger
            } else {
                text_col
            };
        let header_el = header_row(title, title_col, fs, None);
        col = spec.push(col, &mut y, header_el, header_h, gap);

        if self.addr_open {
            return container(self.addr_panel(col, &mut y, spec, fs, settings, t, alpha))
                .padding(inset_y(vpad))
                .width(Length::Fixed(self.shell.geo.surface_w))
                .height(Length::Fixed(self.shell.h as f32))
                .clip(true)
                .into();
        }

        if let Some(wx) = &self.weather {
            let mut list_col = column![].spacing(2).width(Length::Fill);

            for (i, line) in wx.tooltip_lines.iter().take(MAX_LINES).enumerate() {
                let color = if line.contains("Danger") || line.contains("Storm") {
                    danger
                } else if line.contains("Alert") || line.contains("Rain") || line.contains("Snow") {
                    warning
                } else {
                    text_col
                };

                let mut txt = text(line)
                    .size((fs) as f32)
                    .font(iced::Font::MONOSPACE)
                    .color(color)
                    .wrapping(iced::widget::text::Wrapping::None);
                if i == 0 {
                    txt = txt.bold();
                }
                let row_el = row![txt]
                    .align_y(Alignment::Center)
                    .width(Length::Fill)
                    .into();
                list_col = spec.push(list_col, &mut y, row_el, cell_h(fs), 2.0);
            }

            col = col.push(list_col);

            col = spec.push(col, &mut y, self.address_row(text_col, fs), cell_h(fs), GAP);
        } else if self.fetched {
            // The address box opens itself when the fetch fails; this is what
            // is left if the user closed it again.
            let reason = match &self.error {
                Some(e) => e.clone(),
                None => "the request failed".to_string(),
            };
            col = explain(
                spec,
                col,
                &mut y,
                &format!("Weather unavailable: {reason}"),
                fs as f32,
                warning,
            );

            col = spec.push(col, &mut y, self.address_row(text_col, fs), cell_h(fs), GAP);
        }

        container(col)
            .padding(inset_y(vpad))
            .width(Length::Fixed(self.shell.geo.surface_w))
            .height(Length::Fixed(self.shell.h as f32))
            .clip(true)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::{addr_hint_row_h, cell_h, chars_per_line, wrapped_lines};

    #[test]
    fn a_long_address_wraps_instead_of_running_past_the_edge() {
        let per = chars_per_line(400.0, 20.0);
        assert_eq!(per, 36);
        // Short instructions stay on one line.
        assert_eq!(wrapped_lines("Type where you are.", per), 1);
        assert_eq!(wrapped_lines("Press Enter to search.", per), 1);
        // A full display name needs three lines, and gets all three.
        assert_eq!(
            wrapped_lines(
                "1600 Pennsylvania Avenue Northwest, Washington, District of Columbia, United States",
                per
            ),
            3
        );
        // A word with no space in it breaks inside itself rather than hanging
        // outside the body.
        assert_eq!(wrapped_lines(&"x".repeat(80), per), 3);
    }

    #[test]
    fn wrapped_hint_reserves_extra_line_height() {
        assert!(addr_hint_row_h(160.0, 14, true) > cell_h(14));
        assert!(addr_hint_row_h(160.0, 28, true) > addr_hint_row_h(420.0, 14, true));
    }
}
