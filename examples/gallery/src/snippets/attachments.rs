//! Snippets of the `attachments` page (compile-checked; see `snippets/mod.rs`).

use gpui::IntoElement;
use mk_theme::Theme;
use mk_ui::{Attachment, AttachmentStatus, Attachments};

fn attachments(theme: &Theme, items: Vec<Attachment>) -> impl IntoElement {
    // [attachments]
    // El estado vive en tu vista: on_files añade, on_remove quita; la lista anima solo.
    Attachments::new("files", theme)
        .items(items)
        .accept("image/*,.pdf")
        .max_size(25 * 1024 * 1024)
        .multiple(true)
        .on_files(|picked, _, _| {
            let _ = picked.len();
        })
        .on_remove(|id, _, _| {
            let _ = id;
        })
    // [/]
}

fn one_file() -> Attachment {
    Attachment::new("a".to_owned(), "informe.pdf".to_owned(), 2_516_582)
        .progress(62.0)
        .status(AttachmentStatus::Uploading)
}
