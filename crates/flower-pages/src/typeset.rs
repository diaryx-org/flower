//! Where a document is set: in this process, in one of twig-export's own
//! templates; wherever the host says ([`crate::Elsewhere`]), in any other.
//!
//! A template is Typst, and Typst has no limit on how long it runs or how
//! much it takes: a `while true {}`, or a layout that never settles, would
//! hold the host, and a fault in Typst itself would take it down. So a host
//! that can sets a template not twig-export's somewhere else: Flower's desktop
//! app, in a typesetter of its own, another process, whose answers it sets
//! through [`layout_here`] and [`pdf_here`]. A host with nowhere else sets it
//! here.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use flower_doc::Format;
use twig_export::pdf::{Layout, Packages, Page, Typesetter};

use crate::Template;
use crate::pdf::{Sheet, Type};

/// A document laid out, here or elsewhere: each page's size
/// and glyphs, and its pieces, twig-export's tiles, each with its picture
/// unless the window has that picture already.
pub struct Laid {
    pub pages: Vec<Page>,
    pub tiles: Vec<Tiled>,
}

/// A piece of a page as laid out: where it is on its page, in points, what
/// it draws as a key, and its picture if the window asking has none of that key.
#[derive(Clone, Debug, PartialEq)]
pub struct Tiled {
    pub page: usize,
    pub top: f64,
    pub height: f64,
    pub width: f64,
    pub key: u128,
    pub picture: Option<Picture>,
}

/// What a piece looks like.
#[derive(Clone, Debug, PartialEq)]
pub enum Picture {
    /// An SVG, which anything can draw and another process can send.
    Svg(String),
    /// What Blitz's renderer draws, without a picture between.
    #[cfg(not(target_arch = "wasm32"))]
    Drawn(crate::drawn::Drawn),
}

impl Picture {
    /// Its SVG, if that is what it is.
    pub fn svg(&self) -> Option<&str> {
        match self {
            Picture::Svg(svg) => Some(svg),
            #[cfg(not(target_arch = "wasm32"))]
            Picture::Drawn(_) => None,
        }
    }

    /// `tile` of `layout`, for a window of this process: drawn by the
    /// renderer if all of it can be, else its SVG.
    pub(crate) fn of(layout: &Layout, tile: &twig_export::tiles::Tile) -> Picture {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(d) = tile.drawing() {
            return Picture::Drawn(crate::drawn::Drawn::new(d, tile.width));
        }
        Picture::Svg(layout.tile_svg(tile))
    }
}

/// `layout` as pages and pieces, a picture made for each piece whose key is
/// not `known`, once, by `picture`.
fn laid(
    layout: &Layout,
    known: &HashSet<u128>,
    picture: impl Fn(&Layout, &twig_export::tiles::Tile) -> Picture,
) -> Laid {
    let mut made = HashSet::new();
    let tiles = layout
        .tiles()
        .iter()
        .map(|t| Tiled {
            page: t.page,
            top: t.top,
            height: t.height,
            width: t.width,
            key: t.key,
            picture: (!known.contains(&t.key) && made.insert(t.key)).then(|| picture(layout, t)),
        })
        .collect();
    Laid {
        pages: layout.pages(),
        tiles,
    }
}

/// What a setting is asked of: a document, how it is set, and on what.
#[derive(Clone, Debug)]
pub struct Job {
    pub source: String,
    pub format: Format,
    pub path: Option<PathBuf>,
    pub ty: Type,
    pub sheet: Sheet,
    /// What the host found for it.
    pub supply: Arc<Supply>,
}

/// What the host finds for a setting that the source does not say: where
/// its pictures are, as the editor draws them, and the room it draws its
/// own views of its directives in. Read on the window's thread, where the
/// host is; a setting is on a worker.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Supply {
    /// Each picture the host found, by its destination as written. One it
    /// was not asked about is read as the editor reads it, against the
    /// document's folder.
    pub pictures: BTreeMap<String, Found>,
    /// The room to leave under each directive the host draws, and each
    /// diagram ([`crate::diagrams`]), in points, by the byte of the source
    /// the block starts at.
    pub rooms: BTreeMap<usize, f32>,
    /// What to draw in a room, by the same byte, where the host draws its
    /// card on paper ([`flower_doc_editor::Host::print_directive`]): a picture's
    /// file. Only a PDF asks for a card: on the screen the host draws in the
    /// room. A diagram is drawn here on both.
    pub drawings: BTreeMap<usize, Arc<[u8]>>,
    /// The code, trimmed, of the Mermaid fences set as their diagrams, which
    /// is not set itself ([`crate::diagrams::hide`]).
    pub hidden: BTreeSet<String>,
    /// Each formula drawn, by the byte it starts at ([`crate::formulas`]).
    /// One that is not here is set as its TeX.
    pub formulas: BTreeMap<usize, twig_export::Formula>,
}

/// Where a picture is.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    /// In a file.
    File(PathBuf),
    /// In hand: a host's own, loaded.
    Bytes(Arc<[u8]>),
    /// Nowhere a picture can be read from: its alt text stands in.
    Missing,
}

impl Supply {
    /// The host's answers as twig-export asks for them, for a document in
    /// the folder `dir`, whose bytes as set are at `global` in the
    /// document's (a chunk's, a source with a stand-in in it). Set to be
    /// `shown` in a window, its pictures are the copies a screen draws
    /// ([`crate::shown`]); else, for a PDF, the originals.
    pub fn hooks<'a>(
        &'a self,
        dir: Option<&'a Path>,
        global: &'a dyn Fn(usize) -> Option<usize>,
        shown: bool,
    ) -> impl twig_export::Hooks + 'a {
        Supplied {
            supply: self,
            dir,
            global,
            shown,
        }
    }

    /// A key of what it supplies that does not read the pictures' bytes:
    /// a picture in hand is the same picture while it is the same `Arc`.
    pub fn pictures_key(&self, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        for (dest, found) in &self.pictures {
            dest.hash(h);
            match found {
                Found::File(p) => (0u8, p).hash(h),
                Found::Bytes(b) => (1u8, Arc::as_ptr(b) as *const u8 as usize, b.len()).hash(h),
                Found::Missing => 2u8.hash(h),
            }
        }
    }
}

struct Supplied<'a> {
    supply: &'a Supply,
    dir: Option<&'a Path>,
    global: &'a dyn Fn(usize) -> Option<usize>,
    shown: bool,
}

impl twig_export::Hooks for Supplied<'_> {
    fn picture(&self, destination: &str) -> twig_export::Picture {
        use twig_export::Picture;
        let found = match self.supply.pictures.get(destination) {
            Some(f) => f.clone(),
            None => match flower_doc_editor::media_path(destination, self.dir) {
                Some(p) => Found::File(p),
                None => Found::Missing,
            },
        };
        let bytes = match found {
            Found::File(p) => read(&p),
            Found::Bytes(b) if settable(&b) => Some(b),
            Found::Bytes(_) | Found::Missing => None,
        };
        match bytes {
            Some(b) if self.shown => Picture::Bytes(crate::shown::shown(&b)),
            Some(b) => Picture::Bytes(b),
            None => Picture::Missing,
        }
    }

    fn room(&self, at: usize) -> Option<f64> {
        let at = (self.global)(at)?;
        self.supply.rooms.get(&at).map(|&h| f64::from(h))
    }

    fn room_drawing(&self, at: usize) -> Option<Arc<[u8]>> {
        let at = (self.global)(at)?;
        self.supply.drawings.get(&at).cloned()
    }

    fn formula(&self, at: usize, _tex: &str, _display: bool) -> Option<twig_export::Formula> {
        let at = (self.global)(at)?;
        self.supply.formulas.get(&at).cloned()
    }
}

/// Whether `bytes` are a picture Typst draws: a PNG, JPEG, GIF or WebP
/// whose header reads, or an SVG. Typst refuses any other as an error that
/// fails the whole document, where a picture it cannot draw is to be its
/// alt text.
pub fn settable(bytes: &[u8]) -> bool {
    let raster = bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        || bytes.starts_with(b"GIF8")
        || (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"));
    let text = !raster && bytes.iter().take(512).all(|&b| b != 0);
    (raster || text) && flower_doc_editor::picture_size(bytes).is_some()
}

/// The file at `path`, read once while it is unchanged, if it is a picture
/// Typst draws ([`settable`]).
fn read(path: &Path) -> Option<Arc<[u8]>> {
    type Read = HashMap<PathBuf, (std::time::SystemTime, u64, Arc<[u8]>)>;
    static READ: OnceLock<Mutex<Read>> = OnceLock::new();
    let meta = std::fs::metadata(path).ok()?;
    let stamp = (meta.modified().ok()?, meta.len());
    let read = READ.get_or_init(Mutex::default);
    if let Some((m, l, b)) = read.lock().ok()?.get(path)
        && (*m, *l) == stamp
    {
        return Some(Arc::clone(b));
    }
    let bytes: Arc<[u8]> = std::fs::read(path).ok().filter(|b| settable(b))?.into();
    read.lock()
        .ok()?
        .insert(path.to_path_buf(), (stamp.0, stamp.1, Arc::clone(&bytes)));
    Some(bytes)
}

/// `job` laid out, with a picture for each piece whose key is not `known`.
pub fn layout(job: &Job, known: &HashSet<u128>) -> Result<Laid, String> {
    match crate::setup().elsewhere.as_ref() {
        Some(e) if !is_ours(&job.ty.template) => e.layout(job, known),
        _ => layout_as(job, known, Picture::of),
    }
}

/// `job` as a PDF. In a browser `fonts::pdf` is.
#[cfg(not(target_arch = "wasm32"))]
pub fn pdf(job: &Job) -> Result<Vec<u8>, String> {
    match crate::setup().elsewhere.as_ref() {
        Some(e) if !is_ours(&job.ty.template) => e.pdf(job),
        _ => pdf_here(job),
    }
}

/// `job` laid out in this process, whatever its template, each picture an
/// SVG: a typesetter's own process sends them to the window's.
pub fn layout_here(job: &Job, known: &HashSet<u128>) -> Result<Laid, String> {
    layout_as(job, known, |l, t| Picture::Svg(l.tile_svg(t)))
}

fn layout_as(
    job: &Job,
    known: &HashSet<u128>,
    picture: impl Fn(&Layout, &twig_export::tiles::Tile) -> Picture,
) -> Result<Laid, String> {
    let set = here(job, true).map(|l| laid(&l, known, picture));
    settle();
    set
}

/// `job` as a PDF, set in this process, whatever its template.
#[cfg(not(target_arch = "wasm32"))]
pub fn pdf_here(job: &Job) -> Result<Vec<u8>, String> {
    let pdf = here(job, false).and_then(|l| l.pdf().map_err(|e| format!("{e:#}")));
    settle();
    pdf
}

/// Check, in this process, that the template `key` sets a sample in each
/// of `layouts`: what makes an installed template one the views can set.
#[cfg(not(target_arch = "wasm32"))]
pub fn check_here(key: &str, layouts: &[String]) -> Result<(), String> {
    let checked = typesetter()
        .check(key, layouts)
        .map_err(|e| format!("{e:#}"));
    settle();
    checked
}

/// Let go of what Typst remembers and has not used for ten settings, as its
/// own `watch` does. Typst keeps every step of every setting so that the next
/// is quick, and lets go of none of it by itself: a paragraph typed in is a
/// new one at each letter, and an hour's typing would be gigabytes. To be
/// called once a setting, whole or in chunks, after it.
pub(crate) fn settle() {
    comemo::evict(10);
}

/// Whether a template is data, twig-export's own or a person's, and so set
/// in this process: only a template that is Typst is code of its writer's.
fn is_ours(t: &Template) -> bool {
    twig_export::templates::is_data(t.key())
}

/// The process's typesetter: the host's own faces ahead of the embedded
/// and the system's, the host's folder of templates, if it has one, and
/// today, which many templates date a document by.
fn typesetter() -> &'static Typesetter {
    static TYPESETTER: OnceLock<Typesetter> = OnceLock::new();
    TYPESETTER.get_or_init(|| {
        let setup = crate::setup();
        let packages = match &setup.packages {
            Some(dir) => Packages::new([dir.clone()]),
            None => Packages::default(),
        };
        let packages = match &setup.data {
            Some(dir) => packages.with_data(dir.clone()),
            None => packages,
        };
        #[cfg(not(target_arch = "wasm32"))]
        let typesetter = Typesetter::new().with_fonts(setup.fonts.iter().cloned());
        // Never `new` in a browser: it has every font Typst ships with
        // compiled in.
        #[cfg(target_arch = "wasm32")]
        let typesetter = Typesetter::shelved(setup.served.as_ref().map_or_else(
            || twig_export::fonts::Shelf::new("[]").expect("an empty shelf"),
            |s| s.shelf.clone(),
        ));
        typesetter.with_packages(packages).with_today(Some(today()))
    })
}

/// `job` laid out in this process, to be `shown` in a window or, if not,
/// for a PDF ([`Supply::hooks`]).
pub fn here(job: &Job, shown: bool) -> Result<Layout, String> {
    set(job, &words(job, shown)?)
}

/// `job`'s `words`, laid out in this process.
pub(crate) fn set(job: &Job, words: &twig_export::Words) -> Result<Layout, String> {
    here_words(words, root(job.path.as_deref())).map_err(|e| fault(&job.ty.template).unwrap_or(e))
}

/// `job` rendered, to be laid out as [`here`] says.
pub(crate) fn words(job: &Job, shown: bool) -> Result<twig_export::Words, String> {
    let tree = flower_doc::parse_tree(&job.source, job.format).map_err(|e| e.to_string())?;
    let mut cfg = crate::pdf::config(&job.ty, job.sheet);
    cfg.document.raw_preamble = crate::diagrams::hide(&job.supply);
    let hooks = job
        .supply
        .hooks(job.path.as_deref().and_then(Path::parent), &Some, shown);
    twig_export::render_words_with(tree, &job.source, &cfg, &hooks).map_err(|e| format!("{e:#}"))
}

/// What is wrong with a person's own template, in the words of its file:
/// what to say when a document would not set in it, in place of what Typst
/// says of a package it could not load. `None` if nothing is, or it is not
/// one of theirs.
pub fn fault(template: &Template) -> Option<String> {
    let dir = crate::setup().data.as_deref()?;
    fault_in(dir, template.key())
}

fn fault_in(dir: &Path, key: &str) -> Option<String> {
    use twig_export::templates as tx;
    let spec = tx::Spec::parse(key).filter(|_| tx::is_data(key))?;
    let Some(path) = tx::data_in(dir, &spec.name) else {
        return Some(format!(
            "There is no template \u{201c}{}\u{201d} in {} any more.",
            spec.name,
            dir.display()
        ));
    };
    let wrong = tx::read_data(&path).err()?;
    let file = path.file_name()?.to_string_lossy();
    // The cause alone: the context around it is the path.
    Some(format!("In {file}, {}", wrong.root_cause()))
}

/// Words already rendered, laid out in this process.
pub fn here_words(words: &twig_export::Words, root: &Path) -> Result<Layout, String> {
    typesetter()
        .lay_out(words, root)
        .map_err(|e| format!("{e:#}"))
}

/// The folder a document at `path` finds its pictures in.
pub fn root(path: Option<&Path>) -> &Path {
    path.and_then(Path::parent)
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

/// Today's date, in UTC, as (year, month, day).
pub(crate) fn today() -> (i32, u8, u8) {
    // The editor's clock: std has none in a browser tab.
    let secs = flower_doc_editor::clock::SystemTime::now()
        .duration_since(flower_doc_editor::clock::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    // Howard Hinnant's days-to-civil.
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let y = (yoe + era * 400 + i64::from(m <= 2)) as i32;
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_template_with_a_mistake_is_said_by_its_file_and_the_key() {
        let dir = std::env::temp_dir().join(format!("flower-fault-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("essay.toml");
        std::fs::write(&file, "label = \"Essay\"\n[page]\nmargin = \"wide\"\n").unwrap();
        let said = fault_in(&dir, "@data/essay:0.1.0").unwrap();
        assert!(said.contains("In essay.toml,"), "{said}");
        assert!(said.contains("page.margin"), "{said}");
        std::fs::write(&file, "label = \"Essay\"\n[page]\nmargin = \"2in\"\n").unwrap();
        assert_eq!(fault_in(&dir, "@data/essay:0.1.0"), None);
        std::fs::remove_file(&file).unwrap();
        let said = fault_in(&dir, "@data/essay:0.1.0").unwrap();
        assert!(said.contains("no template"), "{said}");
        // None of the person's own.
        assert_eq!(fault_in(&dir, "mla"), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
