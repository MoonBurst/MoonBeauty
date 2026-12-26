//! The email window: the folder list, the message list and the reader.

use super::*;
// The glob brings `column` in twice, as a function and as a macro; name it
// once so `column![...]` resolves.
use iced::widget::column;

impl EmailOverlay {
    pub fn view<'a>(
        &'a self,
        theme: &'a ShellTheme,
        settings: &'a ShellSettings,
    ) -> Element<'a, EmailMessage> {
        let (win_w, win_h) = settings.get_window_size("email", 1280, 800);
        let us = (win_h / 1000.0).clamp(0.6, 2.0);
        let fs_main = theme.font_size_overlay as f32;
        let fs_sub = (theme.font_size_overlay as f32) - 2.0;
        let fs_head = (theme.font_size_overlay as f32) + 4.0;
        let cut = box_cut(theme.scale);

        let (cut_f, angle_deg, header_inset, body_inset, footer_inset) =
            hex_card_insets(theme, win_w, win_h);

        if self.is_logging_in {
            let email_input = text_input("you@gmail.com", &self.login_email)
                .font(shell_font(iced::font::Weight::Normal))
                .on_input(EmailMessage::LoginEmailChanged)
                .padding(overlay_input_padding(theme))
                .style(overlay_input_style(theme));
            let pass_input = text_input("App Password", &self.login_password)
                .font(shell_font(iced::font::Weight::Normal))
                .on_input(EmailMessage::LoginPasswordChanged)
                .secure(true)
                .padding(overlay_input_padding(theme))
                .style(overlay_input_style(theme));
            let imap_input = text_input("imap.gmail.com", &self.login_imap)
                .font(shell_font(iced::font::Weight::Normal))
                .on_input(EmailMessage::LoginImapChanged)
                .padding(overlay_input_padding(theme))
                .style(overlay_input_style(theme));
            let smtp_input = text_input("smtp.gmail.com", &self.login_smtp)
                .font(shell_font(iced::font::Weight::Normal))
                .on_input(EmailMessage::LoginSmtpChanged)
                .padding(overlay_input_padding(theme))
                .style(overlay_input_style(theme));

            let sops_check = checkbox(self.use_sops)
                .label("Encrypt with SOPS")
                .on_toggle(EmailMessage::ToggleSops)
                .size(us * 16.0)
                .text_size(fs_main);

            let sops_key_input = if self.use_sops {
                Some(column![
                    text_input("Age Key (age1... or path/to/keys.txt)", &self.login_sops_key)
                        .font(shell_font(iced::font::Weight::Normal))
                        .on_input(EmailMessage::LoginSopsKeyChanged)
                        .padding(overlay_input_padding(theme))
                        .style(overlay_input_style(theme)),
                    text("Manual CLI equivalent: sops --encrypt --age <key> (or --pgp <fingerprint>) email.json").size(us * 11.0).color(theme.muted)
                ].spacing(4.0 * theme.scale))
            } else {
                None
            };

            let mut form_col = column![
                text("Connect Email Account")
                    .size(fs_head)
                    .bold()
                    .color(theme.text),
                text("Enter your email and app password.").color(theme.muted),
                email_input,
                pass_input,
                hex_button(
                    text("Get Google App Password ↗")
                        .size(us * 12.0)
                        .color(theme.background),
                    Some(EmailMessage::GetAppPassword),
                    theme.success,
                    theme.success,
                    1.0,
                    cut,
                    Padding::from([8.0 * theme.scale, 8.0 * theme.scale]),
                    Length::Fill,
                ),
            ]
            .spacing(12.0 * theme.scale);

            if self.show_advanced_servers {
                form_col = form_col.push(imap_input).push(smtp_input);
            }

            form_col = form_col.push(
                button(
                    text(if self.show_advanced_servers {
                        "Hide Manual Setup"
                    } else {
                        "Manual Server Setup"
                    })
                    .size(us * 12.0)
                    .color(theme.muted),
                )
                .on_press(EmailMessage::ToggleAdvancedServers)
                .style(flat_btn)
                .padding(0.0 * theme.scale),
            );

            form_col = form_col.push(sops_check);
            if let Some(k) = sops_key_input {
                form_col = form_col.push(k);
            }

            form_col = form_col.push(if let Some(err) = &self.login_error {
                text(err).color(theme.danger)
            } else {
                text("").color(theme.danger)
            });

            form_col = form_col.push(
                row![
                    hex_button(
                        text("Save & Login").color(theme.background),
                        Some(EmailMessage::SaveLogin),
                        theme.success,
                        theme.success,
                        0.0,
                        cut,
                        Padding::from([10.0 * theme.scale, 10.0 * theme.scale]),
                        Length::Shrink,
                    ),
                    hex_button(
                        text("Cancel").color(theme.text),
                        Some(EmailMessage::DismissLogin),
                        theme.surface_alt,
                        theme.surface_alt,
                        0.0,
                        cut,
                        Padding::from([10.0 * theme.scale, 10.0 * theme.scale]),
                        Length::Shrink,
                    ),
                ]
                .spacing(10.0 * theme.scale),
            );

            let login_form = form_col
                .spacing(16.0 * theme.scale)
                .padding(40.0 * theme.scale)
                .width(Length::Fixed(500.0 * theme.scale));
            return themed_hex_card(
                win_w,
                win_h,
                cut_f,
                angle_deg,
                theme,
                container(login_form)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill),
            );
        }

        // Main Mail UI
        let mut folder_col = column![].spacing(4.0 * theme.scale);
        for f in &self.folders {
            let is_sel = &self.active_folder == f;
            let col = if is_sel { theme.background } else { theme.text };
            let f_clone = f.clone();

            let f_btn = hex_button(
                text(f)
                    .size(fs_main)
                    .bold()
                    .color(col)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                Some(EmailMessage::SelectFolder(f_clone)),
                if is_sel { theme.success } else { theme.surface_alt },
                theme.border,
                1.0,
                cut,
                Padding::from([8.0 * theme.scale, 12.0 * theme.scale]),
                Length::Fill,
            );
            folder_col = folder_col.push(f_btn);
        }

        if self.is_adding_folder {
            let input = text_input("Folder name...", &self.new_folder_name)
                .font(shell_font(iced::font::Weight::Normal))
                .on_input(EmailMessage::AddFolderChanged)
                .on_submit(EmailMessage::SubmitAddFolder)
                .padding(8.0 * theme.scale)
                .style(overlay_input_style(theme));
            folder_col = folder_col.push(input);
        } else {
            let add_btn = hex_button(
                text("+").size(fs_main).bold().color(theme.background),
                Some(EmailMessage::StartAddFolder),
                theme.success,
                theme.success,
                0.0,
                cut,
                Padding::from([8.0 * theme.scale, 8.0 * theme.scale]),
                Length::FillPortion(1),
            );

            let rem_btn = hex_button(
                text("-").size(fs_main).bold().color(theme.background),
                Some(EmailMessage::RemoveFolder(self.active_folder.clone())),
                theme.danger,
                theme.danger,
                0.0,
                cut,
                Padding::from([8.0 * theme.scale, 8.0 * theme.scale]),
                Length::FillPortion(1),
            );

            let copy_filter_btn = hex_button(
                text("COPY").size(us * 12.0).bold().color(theme.background),
                Some(EmailMessage::CopyGmailFilter),
                theme.text,
                theme.text,
                0.0,
                cut,
                Padding::from([8.0 * theme.scale, 8.0 * theme.scale]),
                Length::FillPortion(1),
            );

            folder_col =
                folder_col.push(row![add_btn, rem_btn, copy_filter_btn].spacing(4.0 * theme.scale));
        }

        let folder_border = if self.focus_pane == 0 {
            theme.success
        } else {
            theme.border
        };
        let folder_bg = ShapeBox::new()
            .shape(ShapeType::Hexagon { cut })
            .background(theme.surface_alt)
            .border(folder_border, theme.control_border_width)
            .size(Length::Fixed(260.0 * theme.scale), Length::Fill);

        let folder_pane = Stack::new().push(folder_bg.view()).push(
            container(folder_col)
                .width(Length::Fixed(260.0 * theme.scale))
                .padding(20.0 * theme.scale),
        );

        let mut mail_col = column![].spacing(6.0 * theme.scale);
        if self.is_loading {
            mail_col = mail_col.push(
                container(text("Loading emails...").color(theme.muted)).padding(10.0 * theme.scale),
            );
        } else if let Some(err) = &self.imap_error {
            mail_col = mail_col.push(
                container(
                    column![
                        text("IMAP Error").color(theme.danger),
                        text(err).color(theme.text),
                        hex_button(
                            text("Reconfigure").size(us * 12.0).color(theme.background),
                            Some(EmailMessage::OpenLogin),
                            theme.danger,
                            theme.danger,
                            1.0,
                            cut,
                            Padding::from([8.0 * theme.scale, 8.0 * theme.scale]),
                            Length::Shrink,
                        )
                    ]
                    .spacing(10.0 * theme.scale),
                )
                .padding(10.0 * theme.scale),
            );
        } else if self.envelopes.is_empty() {
            mail_col = mail_col.push(
                container(text("No messages found.").color(theme.muted))
                    .padding(10.0 * theme.scale),
            );
        } else {
            let visible = self.visible_envelopes();
            if visible.is_empty() {
                mail_col = mail_col.push(
                    container(text("No matching emails.").color(theme.muted))
                        .padding(10.0 * theme.scale),
                );
            }
            for (i, mail) in visible {
                let id = mail.id.clone();
                // ONLY highlight the currently focused index.
                let is_sel = i == self.selected_index;
                let text_color = if is_sel {
                    theme.text_strong
                } else {
                    theme.text
                };
                let border_color = if is_sel { theme.text } else { theme.border };
                let border_width = if is_sel { 2.0 } else { 1.0 };

                let star_icon = if mail.is_starred { "★" } else { "☆" };
                let star_col = if mail.is_starred {
                    theme.success
                } else {
                    theme.muted
                };

                let row_item = hex_button(
                    row![
                        text(star_icon).size(fs_main).color(star_col),
                        column![
                            text(&mail.sender)
                                .size(fs_main)
                                .bold()
                                .color(text_color)
                                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                            text(&mail.subject)
                                .size(fs_sub)
                                .color(theme.muted)
                                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                        ]
                        .spacing(2.0 * theme.scale)
                        .width(Length::Fill)
                    ]
                    .spacing(8.0 * theme.scale)
                    .align_y(iced::alignment::Vertical::Center)
                    .width(Length::Fill),
                    Some(EmailMessage::SelectMail(id)),
                    theme.surface_alt,
                    border_color,
                    border_width,
                    cut,
                    Padding::from([10.0 * theme.scale, 10.0 * theme.scale]),
                    Length::Fill,
                );
                mail_col = mail_col.push(row_item);
            }
        }

        let mail_border = if self.focus_pane == 1 {
            theme.success
        } else {
            theme.border
        };
        let mail_bg = ShapeBox::new()
            .shape(ShapeType::Hexagon { cut })
            .background(theme.surface_alt)
            .border(mail_border, theme.control_border_width)
            .size(Length::Fixed(320.0 * theme.scale), Length::Fill);

        let mail_pane = Stack::new().push(mail_bg.view()).push(
            container(
                scrollable(mail_col)
                    .id(iced::widget::Id::new("email_mail_list"))
                    .style(overlay_scroll_style(theme))
                    .width(Length::Fill)
                    .height(Length::Fill),
            )
            .width(Length::Fixed(320.0 * theme.scale))
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 20.0,
                right: 36.0,
                bottom: 20.0,
                left: 20.0,
            })
            .clip(true),
        );

        let preview_content: Element<'a, EmailMessage> = if self.is_composing {
            let to_input = text_input("To:", &self.compose_to)
                .id(COMPOSE_TO_ID)
                .font(shell_font(iced::font::Weight::Normal))
                .on_input(EmailMessage::ToChanged)
                .padding(overlay_input_padding(theme))
                .style(overlay_input_style(theme));

            let subj_input = text_input("Subject:", &self.compose_subject)
                .id(COMPOSE_SUBJ_ID)
                .font(shell_font(iced::font::Weight::Normal))
                .on_input(EmailMessage::SubjectChanged)
                .padding(overlay_input_padding(theme))
                .style(overlay_input_style(theme));

            let body_input = iced::widget::text_editor(&self.compose_body)
                .id(COMPOSE_BODY_ID)
                .on_action(EmailMessage::BodyChanged)
                .padding(8.0 * theme.scale)
                .height(Length::Fill);

            let suggestions = if !self.compose_to.is_empty() {
                // The same list the key handler steps through, built once.
                let matches: Vec<String> = self.get_autocomplete_matches();

                if !matches.is_empty() {
                    let mut col = column![].spacing(2.0 * theme.scale).width(Length::Fill);
                    for (i, m) in matches.into_iter().enumerate() {
                        let is_sel = self.selected_autocomplete_idx == Some(i);
                        let bg = if is_sel {
                            theme.success
                        } else {
                            theme.surface_alt
                        };
                        let fg = if is_sel { theme.background } else { theme.text };
                        col = col.push(hex_button(
                            text(m.clone()).size(fs_main).color(fg),
                            Some(EmailMessage::SelectContact(m.clone())),
                            bg,
                            theme.border,
                            1.0,
                            cut,
                            Padding::from([4.0 * theme.scale, 4.0 * theme.scale]),
                            Length::Fill,
                        ));
                    }
                    Some(col)
                } else {
                    None
                }
            } else {
                None
            };

            let mut attach_row = row![].spacing(6.0 * theme.scale);
            for (i, p) in self.compose_attachments.iter().enumerate() {
                if let Some(name) = p.file_name() {
                    attach_row = attach_row.push(hex_button(
                        text(format!("{} ✕", name.to_string_lossy()))
                            .size(us * 11.0)
                            .color(theme.background),
                        Some(EmailMessage::RemoveAttachment(i)),
                        theme.warning,
                        theme.warning,
                        0.0,
                        cut,
                        Padding::from([4.0 * theme.scale, 4.0 * theme.scale]),
                        Length::Shrink,
                    ));
                }
            }

            // Fallback: manual file path input for drag-and-drop users
            let manual_attach = row![
                text_input("Or paste file path here...", &self.compose_manual_attach)
                    .font(shell_font(iced::font::Weight::Normal))
                    .on_input(EmailMessage::ManualAttachChanged)
                    .on_submit(EmailMessage::SubmitManualAttach)
                    .padding(6.0 * theme.scale)
                    .size(us * 12.0)
                    .width(Length::Fill)
                    .style(overlay_input_style(theme)),
                hex_button(
                    text("Add").size(us * 12.0).color(theme.background),
                    Some(EmailMessage::SubmitManualAttach),
                    theme.warning,
                    theme.warning,
                    0.0,
                    cut,
                    Padding::from([6.0 * theme.scale, 6.0 * theme.scale]),
                    Length::Shrink,
                )
            ]
            .spacing(4.0 * theme.scale)
            .width(Length::Fill);

            let compose_heading = if self.reply_from_fullview {
                "↩ REPLY"
            } else if self.editing_draft_id.is_some() {
                "EDIT DRAFT"
            } else {
                "NEW MESSAGE"
            };
            let mut compose_col = column![
                text(compose_heading).size(fs_main).color(theme.success),
                to_input,
            ]
            .spacing(10.0 * theme.scale);

            if let Some(s) = suggestions {
                compose_col = compose_col.push(hex_box(
                    s,
                    theme.background,
                    theme.border,
                    1.0,
                    cut,
                    Padding::from([4.0 * theme.scale, 4.0 * theme.scale]),
                    Length::Fill,
                    Length::Shrink,
                ));
            }

            compose_col = compose_col.push(subj_input);
            compose_col = compose_col.push(body_input);
            compose_col = compose_col.push(attach_row);
            compose_col = compose_col.push(manual_attach);
            compose_col = compose_col.push(
                row![
                    hex_button(
                        text("Send").color(theme.background),
                        Some(EmailMessage::SendMail),
                        theme.success,
                        theme.success,
                        0.0,
                        cut,
                        Padding::from([8.0 * theme.scale, 8.0 * theme.scale]),
                        Length::Shrink,
                    ),
                    hex_button(
                        text("Attach").color(theme.background),
                        Some(EmailMessage::AddAttachment),
                        theme.warning,
                        theme.warning,
                        0.0,
                        cut,
                        Padding::from([8.0 * theme.scale, 8.0 * theme.scale]),
                        Length::Shrink,
                    ),
                    hex_button(
                        text("Cancel").color(theme.text),
                        Some(EmailMessage::Dismiss),
                        theme.surface_alt,
                        theme.surface_alt,
                        0.0,
                        cut,
                        Padding::from([8.0 * theme.scale, 8.0 * theme.scale]),
                        Length::Shrink,
                    ),
                    text("Ctrl+S / Ctrl+Enter to send")
                        .size(us * 11.0)
                        .color(theme.muted),
                ]
                .spacing(10.0 * theme.scale)
                .align_y(iced::alignment::Vertical::Center),
            );

            compose_col
                .padding(20.0 * theme.scale)
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else if let Some(email) = &self.parsed_email {
            let mut body_col = column![].spacing(16.0 * theme.scale);

            // Action bar for the currently-viewed message
            let is_draft = self.active_folder == "Drafts"
                || self
                    .active_mail_id
                    .as_deref()
                    .is_some_and(|id| id.starts_with("draft_"));
            let action_bar = if is_draft {
                let draft_id = self.active_mail_id.clone().unwrap_or_default();
                row![
                    hex_button(
                        text("✎ Edit Draft")
                            .size((theme.font_size_normal) as f32)
                            .color(theme.background),
                        Some(EmailMessage::EditDraft(draft_id)),
                        theme.success,
                        theme.success,
                        1.0,
                        cut,
                        Padding::from([6.0 * theme.scale, 14.0 * theme.scale]),
                        Length::Shrink,
                    ),
                    hex_button(
                        text("Delete Draft")
                            .size((theme.font_size_normal) as f32)
                            .color(theme.background),
                        Some(EmailMessage::DeleteSelected),
                        theme.danger,
                        theme.danger,
                        1.0,
                        cut,
                        Padding::from([6.0 * theme.scale, 14.0 * theme.scale]),
                        Length::Shrink,
                    ),
                ]
                .spacing(8.0 * theme.scale)
            } else {
                let in_spam = self.active_folder == "Spam" || self.active_folder == "[Gmail]/Spam";
                let spam_label = if in_spam { "Not Spam" } else { "Mark Spam" };
                let spam_msg = if in_spam {
                    EmailMessage::MarkNotSpam
                } else {
                    EmailMessage::MarkSpam
                };
                row![
                    hex_button(
                        text(spam_label)
                            .size((theme.font_size_normal) as f32)
                            .color(theme.background),
                        Some(spam_msg),
                        theme.warning,
                        theme.warning,
                        1.0,
                        cut,
                        Padding::from([6.0 * theme.scale, 14.0 * theme.scale]),
                        Length::Shrink,
                    ),
                    hex_button(
                        text("Move to Trash")
                            .size((theme.font_size_normal) as f32)
                            .color(theme.background),
                        Some(EmailMessage::DeleteSelected),
                        theme.danger,
                        theme.danger,
                        1.0,
                        cut,
                        Padding::from([6.0 * theme.scale, 14.0 * theme.scale]),
                        Length::Shrink,
                    ),
                    if email.links.len() == 1 {
                        let first_url = email.links[0].1.clone();
                        Element::from(hex_button(
                            text("Open Link")
                                .size((theme.font_size_normal) as f32)
                                .color(theme.background),
                            Some(EmailMessage::OpenLink(first_url)),
                            theme.success,
                            theme.success,
                            1.0,
                            cut,
                            Padding::from([6.0 * theme.scale, 14.0 * theme.scale]),
                            Length::Shrink,
                        ))
                    } else if !email.links.is_empty() {
                        Element::from(
                            text(format!("{} links below", email.links.len()))
                                .size(fs_sub)
                                .color(theme.success),
                        )
                    } else {
                        Element::from(text(""))
                    },
                ]
                .align_y(iced::alignment::Vertical::Center)
                .spacing(8.0 * theme.scale)
            };
            body_col = body_col.push(action_bar);

            // Render Images
            for img_path in &email.images {
                body_col = body_col.push(
                    iced::widget::image(iced::widget::image::Handle::from_path(img_path))
                        .width(Length::Fill)
                        .content_fit(iced::ContentFit::Contain),
                );
            }

            // In-body search matches when Ctrl+F search is active
            let q = self.search_query.trim();
            if !q.is_empty() {
                let matching_lines: Vec<&str> = email
                    .text
                    .lines()
                    .filter(|l| crate::libraries::util::contains_ignore_case(l, q))
                    .take(8)
                    .collect();
                if !matching_lines.is_empty() {
                    let mut m_col =
                        column![text(format!("Matches for '{}':", self.search_query.trim()))
                            .size(fs_sub)
                            .bold()
                            .color(theme.success)]
                        .spacing(4.0 * theme.scale);
                    for line in matching_lines {
                        m_col = m_col.push(
                            text(line)
                                .size(fs_sub)
                                .font(iced::Font::MONOSPACE)
                                .color(theme.warning)
                                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                        );
                    }
                    body_col = body_col.push(hex_box(
                        m_col,
                        theme.background,
                        theme.success,
                        1.0,
                        cut,
                        Padding::from([10.0 * theme.scale, 10.0 * theme.scale]),
                        Length::Fill,
                        Length::Shrink,
                    ));
                }
            }

            // Render Text
            body_col = body_col.push(
                text(&email.text)
                    .size(fs_main)
                    .color(theme.text)
                    .font(iced::Font::MONOSPACE)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            );

            // Render Clickable Links (extracted from HTML <a href> & plain text)
            if !email.links.is_empty() {
                body_col = body_col.push(
                    text("Links (Click to Open in Browser):")
                        .size(fs_main)
                        .bold()
                        .color(theme.success),
                );
                let mut links_col = column![].spacing(6.0 * theme.scale);
                for (label, url) in &email.links {
                    let display_url = crate::libraries::util::truncate_tail(url, 72, "...");
                    let btn_label = if label.is_empty() {
                        display_url
                    } else {
                        format!("{} — {}", label, display_url)
                    };
                    links_col = links_col.push(hex_button(
                        text(btn_label)
                            .size(fs_sub)
                            .color(theme.text)
                            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                        Some(EmailMessage::OpenLink(url.clone())),
                        theme.background,
                        theme.border,
                        1.0,
                        cut,
                        Padding::from([6.0 * theme.scale, 10.0 * theme.scale]),
                        Length::Shrink,
                    ));
                }
                body_col = body_col.push(links_col);
            }

            // Render Attachments
            if !email.attachments.is_empty() {
                body_col = body_col.push(
                    text("Attachments (Click to Preview/Open):")
                        .size(fs_main)
                        .bold()
                        .color(theme.success),
                );
                let mut att_row = row![].spacing(6.0 * theme.scale);
                for (name, _data) in &email.attachments {
                    att_row = att_row.push(hex_button(
                        text(format!("Save {}", name)).color(theme.background),
                        Some(EmailMessage::SaveAttachment(name.clone())),
                        theme.warning,
                        theme.warning,
                        0.0,
                        cut,
                        Padding::from([6.0 * theme.scale, 6.0 * theme.scale]),
                        Length::Shrink,
                    ));
                }
                body_col = body_col.push(att_row);
            }

            scrollable(
                container(body_col)
                    .padding(20.0 * theme.scale)
                    .width(Length::Fill),
            )
            .style(overlay_scroll_style(theme))
            .height(Length::Fill)
            .width(Length::Fill)
            .into()
        } else {
            let display_text = if self.active_mail_id.is_some() {
                "Loading..."
            } else {
                "No message loaded. Select an email with ↑/↓."
            };
            scrollable(
                container(text(display_text).size(fs_main).color(theme.muted))
                    .padding(20.0 * theme.scale)
                    .width(Length::Fill),
            )
            .style(overlay_scroll_style(theme))
            .height(Length::Fill)
            .width(Length::Fill)
            .into()
        };

        let preview_border = if self.focus_pane == 2 {
            theme.success
        } else {
            theme.border
        };
        let preview_bg = ShapeBox::new()
            .shape(ShapeType::Hexagon { cut })
            .background(theme.surface_alt)
            .border(preview_border, theme.control_border_width)
            .size(Length::Fill, Length::Fill);

        let preview_pane = Stack::new().push(preview_bg.view()).push(
            container(preview_content)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(20.0 * theme.scale),
        );

        // Fullscreen: single-column preview with a back button.
        // 3-pane: folders | list | preview.
        let main_row: Element<'a, EmailMessage> = if self.fullscreen_read
            && self.parsed_email.is_some()
            && !self.is_composing
            && !self.is_logging_in
        {
            let (cur_subject, cur_sender) = self
                .envelopes
                .iter()
                .find(|e| Some(&e.id) == self.active_mail_id.as_ref())
                .map(|e| (e.subject.clone(), e.sender.clone()))
                .unwrap_or_default();
            let back_btn = hex_button(
                text("\u{2190} Back (Esc)").size(fs_sub).color(theme.text),
                Some(EmailMessage::ExitFullscreen),
                theme.surface_alt,
                theme.border,
                1.0,
                cut,
                Padding::from([6.0 * theme.scale, 12.0 * theme.scale]),
                Length::Shrink,
            );
            let fullscreen_header = container(
                row![
                    back_btn,
                    // Subject takes the free middle and wraps inside it, so a
                    // long subject cannot push the sender and Reply off-card.
                    container(
                        text(cur_subject)
                            .size(fs_head)
                            .bold()
                            .color(theme.text)
                            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                            .align_x(iced::Alignment::Center),
                    )
                    .width(Length::Fill)
                    .clip(true),
                    text(cur_sender).size(fs_sub).color(theme.muted),
                    text("· Enter to reply ·").size(fs_sub).color(theme.muted),
                    hex_button(
                        text("↩ Reply").size(fs_sub).color(theme.text),
                        Some(EmailMessage::ReplySelected),
                        theme.surface_alt,
                        theme.border,
                        1.0,
                        cut,
                        Padding::from([4.0 * theme.scale, 8.0 * theme.scale]),
                        Length::Shrink,
                    ),
                ]
                .spacing(16.0 * theme.scale)
                .align_y(iced::alignment::Vertical::Center)
                .width(Length::Fill),
            )
            .width(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: body_inset,
                bottom: 0.0,
                left: body_inset,
            });
            column![fullscreen_header, preview_pane]
                .spacing(12.0 * theme.scale)
                .height(Length::Fill)
                .into()
        } else {
            let layout = row![folder_pane, mail_pane, preview_pane]
                .spacing(16.0 * theme.scale)
                .height(Length::Fill);
            layout.into()
        };

        let mut header_row = row![text("EMAIL CLIENT").size(fs_head).bold().color(theme.text),]
            .align_y(iced::alignment::Vertical::Center)
            .spacing(10.0 * theme.scale);

        if let Some(ref notice) = self.status_notice {
            header_row = header_row.push(text(notice).size(fs_sub).color(theme.success));
        }
        header_row = header_row.push(iced::widget::space::horizontal());

        if !self.is_composing && self.active_mail_id.is_some() {
            header_row = header_row
                .push(hex_button(
                    text("View in Browser").size(fs_sub).color(theme.background),
                    Some(EmailMessage::OpenInBrowser),
                    theme.warning,
                    theme.warning,
                    1.0,
                    cut,
                    Padding::from([4.0 * theme.scale, 8.0 * theme.scale]),
                    Length::Shrink,
                ))
                .push(hex_button(
                    text("Save Contact").size(fs_sub).color(theme.text),
                    Some(EmailMessage::SaveContact),
                    theme.surface_alt,
                    theme.border,
                    1.0,
                    cut,
                    Padding::from([4.0 * theme.scale, 8.0 * theme.scale]),
                    Length::Shrink,
                ));
        }

        header_row = header_row
            .push(
                hex_button(
                    text("Search")
                        .size(fs_main)
                        .bold()
                        .color(if self.is_searching {
                            theme.success
                        } else {
                            theme.text
                        }),
                    Some(if self.is_searching {
                        EmailMessage::CloseSearch
                    } else {
                        EmailMessage::OpenSearch
                    }),
                    theme.surface_alt,
                    if self.is_searching {
                        theme.success
                    } else {
                        theme.text
                    },
                    1.0,
                    cut,
                    Padding::from([6.0 * theme.scale, 12.0 * theme.scale]),
                    Length::Shrink,
                ),
            )
            .push(
                hex_button(
                    text("Settings").size(fs_main).bold().color(theme.text),
                    Some(EmailMessage::OpenLogin),
                    theme.surface_alt,
                    theme.text,
                    1.0,
                    cut,
                    Padding::from([6.0 * theme.scale, 12.0 * theme.scale]),
                    Length::Shrink,
                ),
            );

        if self.parsed_email.is_some() && !self.is_composing && !self.fullscreen_read {
            header_row = header_row.push(
                hex_button(
                    text("Full View (Enter)").size(fs_sub).color(theme.text),
                    Some(EmailMessage::ToggleFullscreen),
                    theme.surface_alt,
                    theme.border,
                    1.0,
                    cut,
                    Padding::from([4.0 * theme.scale, 8.0 * theme.scale]),
                    Length::Shrink,
                ),
            );
        }

        header_row = header_row.push(
            hex_button(
                text("Compose").size(fs_main).bold().color(theme.success),
                Some(EmailMessage::OpenComposer),
                theme.surface_alt,
                theme.success,
                1.0,
                cut,
                Padding::from([6.0 * theme.scale, 12.0 * theme.scale]),
                Length::Shrink,
            ),
        );

        let footer = container(
            text("Ctrl+↑/↓: Folders  •  ↑/↓: Navigate  •  Enter: Open  •  Ctrl+F: Search  •  n: New  •  s: Star  •  d: Delete  •  c: Save Contact")
                .size(us * 11.0)
                .color(theme.muted)
        ).width(Length::Fill).align_x(iced::alignment::Horizontal::Center);

        let header_container =
            container(header_row.wrap())
                .width(Length::Fill)
                .padding(iced::Padding {
                    top: 0.0,
                    right: header_inset,
                    bottom: 0.0,
                    left: header_inset,
                });

        let main_row_container = container(main_row)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: body_inset,
                bottom: 0.0,
                left: body_inset,
            });

        let footer_container = container(footer)
            .width(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: footer_inset,
                bottom: 0.0,
                left: footer_inset,
            });

        let mut root_col = column![header_container].spacing(12.0 * theme.scale);
        if self.is_searching && !self.is_composing && !self.is_logging_in {
            let search_bar = container(
                row![
                    text("🔍").size(fs_main).color(theme.success),
                    text_input("Search sender, subject, or message...", &self.search_query)
                        .id(EMAIL_SEARCH_ID)
                        .font(shell_font(iced::font::Weight::Normal))
                        .on_input(EmailMessage::SearchChanged)
                        .padding(overlay_input_padding(theme))
                        .size(fs_main)
                        .width(Length::Fill)
                        .style(overlay_input_style(theme)),
                    close_button(
                        EmailMessage::CloseSearch,
                        fs_main,
                        [4.0 * theme.scale, 8.0 * theme.scale],
                        theme.muted,
                    ),
                ]
                .spacing(8.0 * theme.scale)
                .align_y(iced::alignment::Vertical::Center),
            )
            .width(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: body_inset,
                bottom: 0.0,
                left: body_inset,
            });
            root_col = root_col.push(search_bar);
        }
        root_col = root_col.push(main_row_container).push(footer_container);

        themed_hex_card(
            win_w,
            win_h,
            cut_f,
            angle_deg,
            theme,
            root_col.padding(inset_top_bottom(20.0, 20.0)),
        )
    }
}
