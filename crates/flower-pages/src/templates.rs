//! The templates a document can be set in: twig-export's own, a person's own
//! in the host's folder of them ([`crate::Setup::data`]), and any the host
//! has installed. The first two are data, a file of settings each
//! (`twig_export::data`), and are set in this process; the last are Typst
//! packages (`twig_export::templates`), and are set where the host says.
//!
//! Installing one — fetching it from Typst Universe, adapting it, checking
//! it sets — is the host's: nothing here reaches the network.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

pub use twig_export::data::Field;
use twig_export::templates as tx;

/// The template the pages, the reflowed view and a PDF are set in, by what
/// names it: one of twig-export's, by its name (`classic`), or one
/// installed, by its package's spec (`@adapted/charged-ieee:0.1.4`).
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub struct Template(String);

impl Template {
    /// The template `key` names, if it can name one.
    pub fn parse(key: &str) -> Option<Template> {
        valid(key).then(|| Template(key.to_owned()))
    }

    /// What names it, as stored.
    pub fn key(&self) -> &str {
        &self.0
    }
}

impl Default for Template {
    fn default() -> Self {
        Template(FALLBACK.to_owned())
    }
}

/// A template, as a menu lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// What a setting stores: a built-in's name, or a package's spec.
    pub key: String,
    pub label: String,
    /// Whether it sets a reflowed page; one that does not is reflowed in
    /// Classic.
    pub reflows: bool,
    /// Whether it is twig-export's own.
    pub builtin: bool,
    /// What it asks of a document's frontmatter.
    pub fields: Vec<Field>,
}

/// How many times the host's templates have changed under it.
static REVISION: AtomicU64 = AtomicU64::new(0);

/// Tell the views that a template's file has changed, so that what is set
/// in it is set again; the host then updates its pages.
pub fn changed() {
    REVISION.fetch_add(1, Ordering::Relaxed);
}

/// Which reading of the templates this is.
pub(crate) fn revision() -> u64 {
    REVISION.load(Ordering::Relaxed)
}

/// The template a reflowed view falls back to.
pub const FALLBACK: &str = "classic";

/// Every template: the built-ins, then those the host installed.
pub fn all() -> Vec<Entry> {
    let mut out = builtins().to_vec();
    if let Some(installed) = &crate::setup().installed {
        out.extend(installed());
    }
    out
}

/// twig-export's own templates.
pub fn builtins() -> &'static [Entry] {
    static BUILTINS: OnceLock<Vec<Entry>> = OnceLock::new();
    BUILTINS.get_or_init(|| {
        tx::BUILTIN
            .iter()
            .map(|b| {
                let t = b.data();
                Entry {
                    key: b.name.into(),
                    label: t.label,
                    reflows: true,
                    builtin: true,
                    fields: t.fields,
                }
            })
            .collect()
    })
}

/// The template a setting names.
pub fn entry(key: &str) -> Option<Entry> {
    all().into_iter().find(|e| e.key == key)
}

/// Whether `key` names a template that can be: a built-in, or a spec.
pub fn valid(key: &str) -> bool {
    tx::spec(key).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_builtins_lead_and_reflow() {
        let all = all();
        let keys: Vec<&str> = all.iter().take(3).map(|e| e.key.as_str()).collect();
        assert_eq!(keys, ["classic", "modern", "editorial"]);
        assert!(all.iter().take(3).all(|e| e.builtin && e.reflows));
    }
}
