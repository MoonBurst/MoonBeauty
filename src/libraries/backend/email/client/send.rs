//! Sending: one message over SMTP, with its attachments.

use super::*;

pub async fn send_message(
    to: &str,
    subject: &str,
    body: &str,
    attachments: Vec<(String, Vec<u8>)>,
) -> Result<(), String> {
    use lettre::message::{header::ContentDisposition, MultiPart, SinglePart};

    fn mime_for(name: &str) -> lettre::message::header::ContentType {
        let lower = name.to_lowercase();
        let mime = if lower.ends_with(".png") {
            "image/png"
        } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
            "image/jpeg"
        } else if lower.ends_with(".gif") {
            "image/gif"
        } else if lower.ends_with(".webp") {
            "image/webp"
        } else if lower.ends_with(".pdf") {
            "application/pdf"
        } else if lower.ends_with(".txt") {
            "text/plain; charset=utf-8"
        } else if lower.ends_with(".zip") {
            "application/zip"
        } else if lower.ends_with(".mp3") {
            "audio/mpeg"
        } else if lower.ends_with(".mp4") {
            "video/mp4"
        } else {
            "application/octet-stream"
        };
        lettre::message::header::ContentType::parse(mime).unwrap_or_else(|_| {
            lettre::message::header::ContentType::parse("application/octet-stream").unwrap()
        })
    }

    let cfg = load_config();
    let from_addr: Mailbox = cfg
        .email
        .parse()
        .map_err(|_| "Invalid from address".to_string())?;
    let to_addr: Mailbox = to.parse().map_err(|_| "Invalid to address".to_string())?;

    crate::dbg_log!("[send] building message: {} attachments", attachments.len());
    for (name, data) in &attachments {
        crate::dbg_log!("[send]   attachment: {} ({} bytes)", name, data.len());
    }

    let email = if attachments.is_empty() {
        Message::builder()
            .from(from_addr)
            .to(to_addr)
            .subject(subject)
            .header(lettre::message::header::ContentType::TEXT_PLAIN)
            .body(body.to_string())
            .map_err(|e| e.to_string())?
    } else {
        // First .singlepart() on MultiPartBuilder consumes it and returns MultiPart.
        // Subsequent .singlepart() calls on MultiPart return MultiPart (mut self).
        let mut multipart: MultiPart = MultiPart::mixed().singlepart(
            SinglePart::builder()
                .header(lettre::message::header::ContentType::TEXT_PLAIN)
                .body(body.to_string()),
        );

        for (name, data) in attachments {
            let content_type = mime_for(&name);
            crate::dbg_log!("[send] attaching {} as {:?}", name, content_type);
            let part = SinglePart::builder()
                .header(content_type)
                .header(ContentDisposition::attachment(&name))
                .body(data);
            multipart = multipart.singlepart(part);
        }

        let built = Message::builder()
            .from(from_addr)
            .to(to_addr)
            .subject(subject)
            .multipart(multipart)
            .map_err(|e| format!("Build failed: {}", e))?;

        // Log the raw MIME structure so we can verify attachments are inside
        if let Ok(raw) = String::from_utf8(built.formatted()) {
            let has_attachment = raw.contains("Content-Disposition: attachment");
            let content_type_count = raw.matches("Content-Type:").count();
            crate::dbg_log!(
                "[send] MIME check: attachment_header={} content_types={} total_bytes={}",
                has_attachment,
                content_type_count,
                raw.len()
            );
            // Print header section only — the body starts after the first blank line
            // so body content isn't leaked into mbs-standalone-*.log.
            crate::dbg_log!("[send] ─── MIME HEADERS ───");
            for line in raw.lines().take(40) {
                if line.is_empty() {
                    crate::dbg_log!("[send] ... (body omitted)");
                    break;
                }
                crate::dbg_log!("[send] {}", line);
            }
            crate::dbg_log!("[send] ─── MIME END ───");
        }

        built
    };

    let pass = resolve_password(&cfg).await;
    let creds = Credentials::new(cfg.email.clone(), pass);
    let mailer: AsyncSmtpTransport<Tokio1Executor> =
        AsyncSmtpTransport::<Tokio1Executor>::relay(&cfg.smtp_host)
            .map_err(|e| e.to_string())?
            .port(cfg.smtp_port)
            .credentials(creds)
            .build();
    mailer
        .send(email)
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}
