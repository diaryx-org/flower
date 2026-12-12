//! Putting the document on paper, from a tab: a PDF, downloaded.

use crate::page::Page;

/// File ▸ Export as PDF…: the PDF, set here and handed to the browser as a
/// download named for the document.
pub fn export(page: &Page) {
    let Some(shell) = page.shell() else { return };
    let title = shell.document.title();
    let stem = title.rsplit_once('.').map_or(title.as_str(), |(s, _)| s);
    let name = format!("{stem}.pdf");
    let paper = crate::pdf::paper_of(&crate::app::settings());
    match crate::pdf::of_page(page, paper) {
        Ok(bytes) => {
            let bytes = js_sys::Uint8Array::from(bytes.as_slice());
            if super::document::download_bytes(&name, &bytes.into(), "application/pdf") {
                page.say(&format!("Exported {name}"));
            } else {
                page.say("Export failed");
            }
        }
        Err(e) => page.say(&format!("Export failed: {e}")),
    }
}
