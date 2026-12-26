//! Files of a request. Whoever can see it can add and download them.

use super::{CHANGED, find};
use crate::{
    AppState,
    data::{Attachment, NewAttachment, Role, User},
};
use axum::{
    Extension, Router,
    extract::{DefaultBodyLimit, Multipart, Path, State, multipart::MultipartError},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use zingy::{Scan, prelude::*};

const MB: usize = 1024 * 1024;
/// Also update the limit of the proxies in `deploy/` when changing it.
const MAX_SIZE: usize = 10 * MB;
const TOO_LARGE: &str = "Files can be up to 10 MB.";

pub fn routes() -> Router<AppState> {
    // A little more than the file, to answer with a clear error.
    let limit = DefaultBodyLimit::max(MAX_SIZE + MB);
    Router::new()
        .route("/requests/{id}/files", post(add).layer(limit))
        .route("/requests/{id}/files/{file}", get(download).delete(delete))
        .route("/requests/{id}/files/{file}/picture", get(picture))
}

pub fn form_view(id: i32, error: Option<&str>) -> Html {
    let field = FileField::new("file", "Add a file (up to 10 MB)")
        .drop_area("Choose it or drop it here.")
        .max_size(MAX_SIZE, TOO_LARGE)
        .error(error);
    let hx = Hx::post(format!("/requests/{id}/files"))
        .target("this")
        .swap("outerHTML");
    HxForm::new(hx, field.to_html())
        .with_files()
        .save_text("Attach")
        .without_cancel()
        .to_html()
}

pub fn list_view(request: i32, user: &User, files: &[Attachment]) -> Html {
    let view = |f: &Attachment| {
        let url = format!("/requests/{request}/files/{}", f.id);
        let actions = html! {
            @if looks_like_picture(&f.name) {
                (PictureLink::new(format!("{url}/picture"), &f.name, html! { "View" }))
            }
            @if can_delete(user, f) {
                (Button::new("Delete").label(format!("Delete {}", f.name)).tone(Tone::Danger)
                    .hx(Hx::delete(&url).swap("none").confirm(format!("Delete {}?", f.name))))
            }
        };
        FileItem::new(&f.name, &url, f.size as u64)
            .author(&f.author)
            .added(&f.created_at)
            .actions(actions)
    };
    let list = |list: FileList, f| list.file(view(f));
    files.iter().fold(FileList::new(), list).to_html()
}

fn can_delete(user: &User, file: &Attachment) -> bool {
    user.role >= Role::Admin || file.user_id == user.id
}

/// Reads the file sent, or explains what is wrong with it.
async fn read(mut form: Multipart) -> Result<(String, Vec<u8>), &'static str> {
    let failed = |error: MultipartError| match error.status() {
        StatusCode::PAYLOAD_TOO_LARGE => TOO_LARGE,
        _ => "The file didn't arrive complete. Try again.",
    };
    while let Some(field) = form.next_field().await.map_err(failed)? {
        if field.name() != Some("file") {
            continue;
        }
        let name = clean_name(field.file_name().unwrap_or_default());
        let content = field.bytes().await.map_err(failed)?;
        return match (name.chars().count(), content.len()) {
            (0, _) => Err("Choose a file."),
            (201.., _) => Err("The name of the file is too long."),
            (_, 0) => Err("The file is empty."),
            (_, size) if size > MAX_SIZE => Err(TOO_LARGE),
            _ => Ok((name, content.into())),
        };
    }
    Err("Choose a file.")
}

/// Only the name, without folders or invisible characters that could disguise it.
fn clean_name(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    name.replace(hidden, "").trim().into()
}

async fn add(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(id): Path<i32>,
    form: Multipart,
) -> Result<Response, WebError> {
    find(&state, &user, id).await?;
    let failed =
        |error| (StatusCode::UNPROCESSABLE_ENTITY, form_view(id, Some(error))).into_response();
    let (name, content) = match read(form).await {
        Ok(file) => file,
        Err(error) => return Ok(failed(error)),
    };
    if let Some(antivirus) = &state.antivirus {
        match antivirus.scan(&content).await {
            Ok(Scan::Clean) => {}
            Ok(Scan::Virus(virus)) => {
                tracing::warn!("user:{} sent a file with {virus}", user.id);
                return Ok(failed("This file has a virus. It wasn't added."));
            }
            Err(error) => {
                tracing::error!("a file wasn't added: {error}");
                let text = "The file can't be checked for viruses now. Try again later.";
                return Ok(failed(text));
            }
        }
    }
    let file = NewAttachment {
        request_id: id,
        user_id: user.id,
        name,
        content,
    };
    if !state.db.add_attachment(file).await? {
        return Ok(failed("This request can't have more files."));
    }
    Ok((Actions::new().event(CHANGED), form_view(id, None)).into_response())
}

async fn download(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path((id, file)): Path<(i32, i32)>,
) -> Result<Response, WebError> {
    find(&state, &user, id).await?;
    let (name, content) = state.db.get_attachment(id, file).await?;
    // Always as a download: opened here, a page could act as whoever opens it.
    let headers = [
        (header::CONTENT_TYPE, "application/octet-stream".to_owned()),
        (
            header::CONTENT_DISPOSITION,
            format!("attachment; filename*=UTF-8''{}", encode(&name)),
        ),
        (header::CACHE_CONTROL, "private, no-store".to_owned()),
    ];
    Ok((headers, content).into_response())
}

/// Whether to offer to see it here. What it really is, [`picture`] checks.
fn looks_like_picture(name: &str) -> bool {
    let extension = name.rsplit_once('.').map(|(_, end)| end.to_lowercase());
    extension.is_some_and(|e| ["png", "jpg", "jpeg", "gif", "webp"].contains(&e.as_str()))
}

/// The type of a picture, from its first bytes. Not SVG, which can have scripts.
fn picture_type(content: &[u8]) -> Option<&'static str> {
    match content {
        [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        _ => None,
    }
}

/// To see it in the page. Anything that isn't a picture is only for downloading.
async fn picture(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path((id, file)): Path<(i32, i32)>,
) -> Result<Response, WebError> {
    find(&state, &user, id).await?;
    let (_, content) = state.db.get_attachment(id, file).await?;
    let kind = picture_type(&content).ok_or(WebError::NotFound)?;
    let headers = [
        (header::CONTENT_TYPE, kind),
        (header::CACHE_CONTROL, "private, no-store"),
    ];
    Ok((headers, content).into_response())
}

/// Encodes a name for `Content-Disposition`.
fn encode(name: &str) -> String {
    let encode = |byte: u8| match byte {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'-' | b'_' => (byte as char).to_string(),
        _ => format!("%{byte:02X}"),
    };
    name.bytes().map(encode).collect()
}

async fn delete(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path((id, file)): Path<(i32, i32)>,
) -> Result<Response, WebError> {
    find(&state, &user, id).await?;
    let files = state.db.list_attachments(id).await?;
    let file = files
        .iter()
        .find(|f| f.id == file)
        .ok_or(WebError::NotFound)?;
    if !can_delete(&user, file) {
        return Err(WebError::Forbidden);
    }
    state.db.delete_attachment(id, file.id, user.id).await?;
    let toast = format!("{} was deleted.", file.name);
    Ok((
        Actions::new().toast(Tone::Success, toast).event(CHANGED),
        html! {},
    )
        .into_response())
}
