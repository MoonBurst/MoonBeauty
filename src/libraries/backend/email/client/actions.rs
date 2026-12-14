//! Message actions: star, trash, spam and delete.

use super::*;

pub async fn toggle_star(id: &str, folder: &str, star: bool) -> Result<(), String> {
    // Numeric-uid and folder gates before IMAP commands.
    if !is_safe_imap_uid(id) {
        return Err(format!("unsafe message id: {:?}", id));
    }
    if !is_safe_imap_folder(folder) {
        return Err(format!("unsafe folder name: {:?}", folder));
    }
    let mut envs = load_index(folder);
    if let Some(env) = envs.iter_mut().find(|e| e.id == id) {
        env.is_starred = star;
        save_index(folder, &envs);
    }

    let mut session = open_session().await?;
    session
        .select(map_gmail_folder(folder))
        .await
        .map_err(|e| e.to_string())?;
    let op = if star {
        "+FLAGS (\\Flagged)"
    } else {
        "-FLAGS (\\Flagged)"
    };
    let _: Vec<_> = session
        .uid_store(id, op)
        .await
        .map_err(|e| e.to_string())?
        .try_collect()
        .await
        .map_err(|e| e.to_string())?;
    let _ = session.logout().await;
    Ok(())
}

async fn imap_move_message(
    id: &str,
    src_imap_folder: &str,
    dest_imap_folder: &str,
) -> Result<(), String> {
    if !is_safe_imap_uid(id) {
        return Err(format!("unsafe message id: {:?}", id));
    }
    if !is_safe_imap_folder(src_imap_folder) {
        return Err(format!("unsafe folder name: {:?}", src_imap_folder));
    }
    if !is_safe_imap_folder(dest_imap_folder) {
        return Err(format!("unsafe folder name: {:?}", dest_imap_folder));
    }
    let mut session = open_session().await?;
    session
        .select(src_imap_folder)
        .await
        .map_err(|e| e.to_string())?;
    session
        .uid_copy(id, dest_imap_folder)
        .await
        .map_err(|e| e.to_string())?;
    let _: Vec<_> = session
        .uid_store(id, r"+FLAGS (\Deleted)")
        .await
        .map_err(|e| e.to_string())?
        .try_collect()
        .await
        .map_err(|e| e.to_string())?;
    let _: Vec<_> = session
        .expunge()
        .await
        .map_err(|e| e.to_string())?
        .try_collect()
        .await
        .map_err(|e| e.to_string())?;
    let _ = session.logout().await;
    Ok(())
}

pub async fn move_to_trash(id: &str, folder: &str) -> Result<(), String> {
    if !is_safe_imap_folder(folder) {
        return Err(format!("unsafe folder name: {:?}", folder));
    }
    imap_move_message(id, &map_gmail_folder(folder), &map_gmail_folder("Trash")).await
}

pub async fn move_to_spam(id: &str, folder: &str) -> Result<(), String> {
    if !is_safe_imap_folder(folder) {
        return Err(format!("unsafe folder name: {:?}", folder));
    }
    imap_move_message(id, &map_gmail_folder(folder), &map_gmail_folder("Spam")).await
}

pub async fn mark_not_spam(id: &str) -> Result<(), String> {
    imap_move_message(id, "[Gmail]/Spam", "INBOX").await
}

pub async fn delete_message(id: &str, folder: &str) -> Result<(), String> {
    // Numeric-uid and folder gates before IMAP commands.
    if !is_safe_imap_uid(id) {
        return Err(format!("unsafe message id: {:?}", id));
    }
    if !is_safe_imap_folder(folder) {
        return Err(format!("unsafe folder name: {:?}", folder));
    }
    let mut envs = load_index(folder);
    envs.retain(|e| e.id != id);
    save_index(folder, &envs);

    let mut session = open_session().await?;
    session
        .select(map_gmail_folder(folder))
        .await
        .map_err(|e| e.to_string())?;
    let _: Vec<_> = session
        .uid_store(id, "+FLAGS (\\Deleted)")
        .await
        .map_err(|e| e.to_string())?
        .try_collect()
        .await
        .map_err(|e| e.to_string())?;
    let _: Vec<_> = session
        .expunge()
        .await
        .map_err(|e| e.to_string())?
        .try_collect()
        .await
        .map_err(|e| e.to_string())?;
    let _ = session.logout().await;
    Ok(())
}

pub async fn fetch_folder_list() -> Result<Vec<String>, String> {
    let mut session = open_session().await?;
    let stream = session
        .list(Some(""), Some("*"))
        .await
        .map_err(|e| e.to_string())?;
    let names: Vec<_> = stream.try_collect().await.map_err(|e| e.to_string())?;
    let mut folders = Vec::new();
    for name in names {
        let n = name.name();
        if n.is_empty() || n == "INBOX" || n.starts_with("[Gmail]") {
            continue;
        }
        // Reject unsafe folder names returned by server LIST.
        if !is_safe_imap_folder(n) {
            eprintln!("[imap] rejecting unsafe folder name from LIST: {:?}", n);
            continue;
        }
        folders.push(n.to_string());
    }
    let _ = session.logout().await;
    folders.sort();
    folders.dedup();
    Ok(folders)
}
