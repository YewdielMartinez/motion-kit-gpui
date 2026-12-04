//! attachments page.

use std::time::Duration;

use gpui::{
    AnyElement, App, Context, Entity, PathPromptOptions, SharedString, Window, div, prelude::*, px,
};
use mk_ui::{
    Attachment, AttachmentStatus, Attachments, GhostButton, Icon, PickedFile,
    attachment_error_banner,
};

use crate::app::Gallery;
use crate::pages::P;

const MAX_SIZE: u64 = 25 * 1024 * 1024;

pub struct AttachmentsDemo {
    items: Vec<Attachment>,
    next: usize,
}

impl Default for AttachmentsDemo {
    fn default() -> Self {
        Self {
            items: seed(),
            next: 3,
        }
    }
}

fn seed() -> Vec<Attachment> {
    vec![
        Attachment::new("att-1".to_owned(), "informe-q4.pdf".to_owned(), 2_516_582)
            .status(AttachmentStatus::Complete),
        Attachment::new(
            "att-2".to_owned(),
            "captura-interfaz.png".to_owned(),
            881_152,
        )
        .progress(62.0)
        .status(AttachmentStatus::Uploading),
        Attachment::new("att-3".to_owned(), "video-demo.mp4".to_owned(), 50_331_648)
            .status(AttachmentStatus::Error),
    ]
}

fn add_picked(g: &mut Gallery, picked: Vec<PickedFile>) -> Vec<SharedString> {
    let mut ids = Vec::new();
    let state = g.state::<AttachmentsDemo>();
    for file in picked {
        state.next += 1;
        let id = SharedString::from(format!("att-{}-{}", state.next, state.items.len()));
        state.items.push(
            Attachment::new(id.clone(), file.name, file.size)
                .progress(6.0)
                .status(AttachmentStatus::Uploading),
        );
        ids.push(id);
    }
    ids
}

fn advance_uploads(g: &mut Gallery, only: Option<&[SharedString]>) -> bool {
    let state = g.state::<AttachmentsDemo>();
    let mut all_done = true;
    for item in &mut state.items {
        let target = only.is_none_or(|ids| ids.contains(&item.id));
        if !target || item.status != AttachmentStatus::Uploading {
            continue;
        }
        let value = (item.progress.unwrap_or(0.0) + 24.0).min(100.0);
        item.progress = Some(value);
        item.status = if value >= 100.0 {
            AttachmentStatus::Complete
        } else {
            all_done = false;
            AttachmentStatus::Uploading
        };
    }
    all_done
}

fn spawn_uploads(this: Entity<Gallery>, ids: Vec<SharedString>, cx: &mut App) {
    if ids.is_empty() {
        return;
    }
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(220))
                .await;
            let done = this
                .update(cx, |g, cx| {
                    let done = advance_uploads(g, Some(&ids));
                    cx.notify();
                    done
                })
                .unwrap_or(true);
            if done {
                break;
            }
        }
    })
    .detach();
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let state = g.state::<AttachmentsDemo>();
    let items = state.items.clone();

    let this = p.this.clone();
    let live = Attachments::new("att-live", t)
        .items(items)
        .accept("image/*,.pdf,.md,.mp4")
        .max_size(MAX_SIZE)
        .max_files(4)
        .multiple(true)
        .on_remove({
            let this = this.clone();
            move |id, _, cx| {
                this.update(cx, |g, cx| {
                    g.state::<AttachmentsDemo>()
                        .items
                        .retain(|item| item.id != id);
                    cx.notify();
                });
            }
        })
        .on_files({
            let this = this.clone();
            move |picked, _, cx| {
                let ids = this.update(cx, |g, _| add_picked(g, picked));
                spawn_uploads(this.clone(), ids, cx);
            }
        })
        .on_choose({
            move |window, cx| {
                let _ = window;
                let receiver = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: true,
                    prompt: Some("Elegir archivos".into()),
                });
                let this = this.clone();
                cx.spawn(async move |cx| {
                    if let Ok(Ok(Some(paths))) = receiver.await {
                        let (accepted, _) = mk_ui::validate_paths(
                            &paths,
                            Some("image/*,.pdf,.md,.mp4"),
                            Some(MAX_SIZE),
                            Some(4),
                            true,
                            0,
                        );
                        let ids = this
                            .update(cx, |g, _| add_picked(g, accepted))
                            .unwrap_or_default();
                        if !ids.is_empty() {
                            let _ = this.update(cx, |g, cx| {
                                g.state::<AttachmentsDemo>();
                                cx.notify();
                            });
                            let _ = cx.update(|cx| spawn_uploads(this.clone(), ids, cx));
                        }
                    }
                })
                .detach();
            }
        });

    let controls = p
        .row(10.0)
        .child(
            GhostButton::new("att-add", t, p.tr("Añadir ejemplo", "Add sample"))
                .icon(Icon::Plus)
                .on_click({
                    let this = p.this.clone();
                    move |_, _, cx| {
                        this.update(cx, |g, cx| {
                            let n = g.state::<AttachmentsDemo>().next + 1;
                            add_picked(
                                g,
                                vec![PickedFile {
                                    path: format!("ejemplo-{n}.md").into(),
                                    name: SharedString::from(format!("ejemplo-{n}.md")),
                                    size: 14_336 + n as u64 * 512,
                                }],
                            );
                            cx.notify();
                        });
                    }
                }),
        )
        .child(
            GhostButton::new("att-advance", t, p.tr("Avanzar subida", "Advance upload"))
                .icon(Icon::ArrowUp)
                .on_click({
                    let this = p.this.clone();
                    move |_, _, cx| {
                        this.update(cx, |g, cx| {
                            advance_uploads(g, None);
                            cx.notify();
                        });
                    }
                }),
        )
        .child(
            GhostButton::new("att-reset", t, p.tr("Reiniciar", "Reset"))
                .icon(Icon::Update)
                .on_click({
                    let this = p.this.clone();
                    move |_, _, cx| {
                        this.update(cx, |g, cx| {
                            let state = g.state::<AttachmentsDemo>();
                            state.items = seed();
                            state.next = 3;
                            cx.notify();
                        });
                    }
                }),
        );

    let disabled = Attachments::new("att-off", t)
        .items(vec![
            Attachment::new("att-off-1".to_owned(), "contrato.pdf".to_owned(), 524_288)
                .status(AttachmentStatus::Complete),
        ])
        .disabled(true);

    let error = attachment_error_banner(
        t,
        p.tr(
            "video.exe: tipo no permitido · copia.zip: supera 25 MB",
            "video.exe: type not allowed · copy.zip: over 25 MB",
        ),
    );

    p.section_page(
        p.tr(
            "Zona para soltar archivos del Explorador y una tarjeta por archivo con icono de tipo, tamaño, progreso y estado. Al añadir, la fila entra con blurIn; al quitar, se va a la izquierda (x −64) mientras la altura se pliega a los 0.18 s; si el tipo o el tamaño no valen, la zona tiembla.",
            "Drop area for files dragged from Explorer and one card per file with its type icon, size, progress and status. Adding rises the row in with blurIn; removing slides it left (x −64) while the height folds at 0.18 s; an invalid type or size shakes the area.",
        ),
        vec![
            p.example(
                p.tr("Adjuntos", "Attachments"),
                Some(p.tr(
                    "Arrastra archivos reales o pulsa la zona para elegir. La subida la simula la galería; en tu app la conduce el estado que devuelves a items().",
                    "Drag real files or click the area to choose. The gallery simulates the upload; in your app the state you feed back into items() drives it.",
                )),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(controls)
                    .child(live),
                Some("attachments"),
            ),
            p.example(
                p.tr("Deshabilitado y error de descarte", "Disabled and drop error"),
                Some(p.tr(
                    "Deshabilitado apaga selector, soltar y quitar. El aviso rojo aparece bajo la lista cuando se rechaza un archivo (tipo, tamaño o cantidad).",
                    "Disabled turns off choosing, dropping and removing. The red notice appears under the list when a file is rejected (type, size or count).",
                )),
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_start()
                    .gap(px(24.0))
                    .child(div().w(px(360.0)).child(disabled))
                    .child(div().w(px(340.0)).child(error)),
                None,
            ),
        ],
    )
}
