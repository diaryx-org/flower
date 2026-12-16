//! Putting the document on paper, from a tab: a PDF, downloaded.

use crate::page::Page;

/// File ▸ Export as PDF…: the PDF, set here, once what draws its diagrams, its formulas and
/// the fonts it wants are fetched, and handed to the browser as a download
/// named for the document.
pub fn export(page: &Page) {
    let Some(shell) = page.shell() else { return };
    let title = shell.document.title();
    let stem = title.rsplit_once('.').map_or(title.as_str(), |(s, _)| s);
    let name = format!("{stem}.pdf");
    let paper = crate::pdf::paper_of(&crate::app::settings());
    let job = match crate::pdf::job_of(page, paper) {
        Ok(job) => job,
        Err(e) => return page.say(&format!("Export failed: {e}")),
    };
    let id = page.window.id();
    // A diagram or a formula the job could not draw yet: made again once it can be.
    if flower_doc_editor::pictures_coming() {
        wasm_bindgen_futures::spawn_local(async move {
            let here = flower_pages::fonts::pictures().await;
            crate::app::on_turn(move || {
                let Some(page) = crate::app::page(id) else {
                    return;
                };
                if here {
                    export(&page);
                } else {
                    page.say(
                        "Export failed: what draws its diagrams and formulas could not be fetched",
                    );
                }
            });
        });
        return;
    }
    wasm_bindgen_futures::spawn_local(async move {
        let said = match flower_pages::fonts::pdf(&job).await {
            Ok(bytes) => {
                let bytes = js_sys::Uint8Array::from(bytes.as_slice());
                if super::document::download_bytes(&name, &bytes.into(), "application/pdf") {
                    format!("Exported {name}")
                } else {
                    "Export failed".into()
                }
            }
            Err(e) => format!("Export failed: {e}"),
        };
        crate::app::on_turn(move || {
            if let Some(page) = crate::app::page(id) {
                page.say(&said);
            }
        });
    });
}
