//! Text Helvetica can't show (Chinese, Greek…) written with an embedded
//! font: it reads back as written, not as "?". With the system's fonts;
//! skips when none has the characters.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Once};

use super::annots::{Annot, Kind};
use super::dossier::{Dossier, Part, build};
use super::stamp::Stamp;
use super::tests::{form_sample, sample, text_of};
use super::textfont::set_font_source;
use super::*;

fn find(dir: &Path, name: &str, depth: u8) -> Option<PathBuf> {
    let mut entries: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).collect();
    entries.sort();
    if let Some(p) = entries.iter().find(|p| p.is_file() && p.file_name().is_some_and(|n| n == name)) {
        return Some(p.clone());
    }
    if depth == 0 {
        return None;
    }
    entries.iter().filter(|p| p.is_dir()).find_map(|p| find(p, name, depth - 1))
}

fn font(names: &[&str]) -> Option<Arc<[u8]>> {
    let path = names.iter().find_map(|n| find(Path::new("/usr/share/fonts"), n, 4))?;
    Some(Arc::from(std::fs::read(path).ok()?))
}

const LATIN: &[&str] = &["DejaVuSans.ttf", "NotoSans-Regular.ttf", "LiberationSans-Regular.ttf"];
const CJK: &[&str] = &["NotoSansCJK-Regular.ttc", "NotoSansCJKsc-Regular.otf", "NotoSansSC-Regular.otf", "wqy-zenhei.ttc", "wqy-microhei.ttc", "DroidSansFallbackFull.ttf", "DroidSansFallback.ttf"];

/// The fonts found, given to the editor (once, for all the tests).
fn fonts() -> (bool, bool) {
    static ONCE: Once = Once::new();
    let (latin, cjk) = (font(LATIN), font(CJK));
    let found = (latin.is_some(), cjk.is_some());
    ONCE.call_once(move || {
        let all: Vec<(Arc<[u8]>, u32)> = [latin, cjk].into_iter().flatten().map(|f| (f, 0)).collect();
        set_font_source(move |_| all.clone());
    });
    found
}

/// The text annotation or widget `id`'s appearance shows, drawn on page
/// `page` alone.
fn shown(data: Vec<u8>, page: usize, id: u32) -> String {
    let mut doc = PdfDoc::open(data, None).unwrap();
    let ap = doc.key_dict(&doc.dict(id).unwrap(), "AP").unwrap().get("N").cloned().unwrap();
    let pn = doc.pages()[page];
    let mut d = doc.dict(pn).unwrap();
    let c = doc.add(deflate(Dict::default(), b"q /Ap Do Q\n"));
    d.set("Contents", Obj::Ref(c, 0));
    d.set("Resources", Obj::Dict(Dict::of(vec![("XObject", Obj::Dict(Dict::of(vec![("Ap", ap)])))])));
    doc.set(pn, Obj::Dict(d));
    text_of(&doc.to_bytes(), page)
}

fn squeeze(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// The project's reader and editor both open it.
fn parses(data: &[u8]) {
    assert!(crate::pdf::pages(data, None).is_ok_and(|p| !p.is_empty()));
    assert!(PdfDoc::open(data.to_vec(), None).is_ok());
}

#[test]
fn greek_and_cyrillic_with_an_embedded_font() {
    if !fonts().0 {
        eprintln!("no Latin font with Greek found, skipping");
        return;
    }
    let mut doc = PdfDoc::open(sample(), None).unwrap();
    let text = "Ελληνικά Кириллица";
    let id = doc.add_annot(&Annot { page: 0, kind: Kind::FreeText, rect: [72.0, 300.0, 400.0, 340.0], contents: text.into(), font_size: 12.0, ..Default::default() });
    doc.stamp_pages(&[1], &Stamp { text: "Ελληνικά {n}".into(), ..Stamp::default() }, 1, None);
    let out = doc.save();
    parses(&out);
    assert_eq!(squeeze(&shown(out.clone(), 0, id)), squeeze(text));
    let page = text_of(&out, 1);
    assert!(page.contains("Ελληνικά000001") || squeeze(&page).contains("Ελληνικά000001"), "{page}");
    // Text Helvetica can show stays in Helvetica.
    let mut doc = PdfDoc::open(sample(), None).unwrap();
    let id = doc.add_annot(&Annot { page: 0, kind: Kind::FreeText, rect: [72.0, 300.0, 400.0, 340.0], contents: "Zoë €5".into(), font_size: 12.0, ..Default::default() });
    let out = doc.save();
    assert!(!String::from_utf8_lossy(&out).contains("Type0"));
    assert_eq!(shown(out, 0, id), "Zoë €5");
}

#[test]
fn chinese_in_annotations_stamps_fields_and_dossiers() {
    if !fonts().1 {
        eprintln!("no CJK font found, skipping");
        return;
    }
    let text = "机密 Confidential";
    let mut doc = PdfDoc::open(sample(), None).unwrap();
    let free = doc.add_annot(&Annot { page: 0, kind: Kind::FreeText, rect: [72.0, 300.0, 400.0, 340.0], contents: text.into(), font_size: 12.0, ..Default::default() });
    let stamp = doc.add_annot(&Annot { page: 0, kind: Kind::Stamp, rect: [72.0, 400.0, 300.0, 450.0], stamp: text.into(), ..Default::default() });
    doc.stamp_pages(&[1], &Stamp { text: "机密 {n}".into(), digits: 0, ..Stamp::default() }, 7, None);
    let out = doc.save();
    parses(&out);
    let got = shown(out.clone(), 0, free);
    assert_eq!(squeeze(&got), squeeze(text), "{got}");
    let got = shown(out.clone(), 0, stamp);
    assert_eq!(squeeze(&got), squeeze("机密 CONFIDENTIAL"), "{got}");
    let page = squeeze(&text_of(&out, 1));
    assert!(page.contains("机密7") && !page.contains('?'), "{page}");

    // A form field filled in Chinese.
    let mut doc = PdfDoc::open(form_sample(), None).unwrap();
    doc.set_field("name", "张三");
    let out = doc.save();
    parses(&out);
    let again = PdfDoc::open(out.clone(), None).unwrap();
    let f = again.fields().into_iter().find(|f| f.name == "name").unwrap();
    assert_eq!(f.value, "张三");
    assert_eq!(squeeze(&shown(out, 0, f.widgets[0].id)), "张三");

    // A dossier with a Chinese title and part.
    let parts = vec![Part { title: "起诉书".into(), data: sample() }];
    let (out, failed) = build(&parts, &Dossier { title: "机密 档案".into(), ..Dossier::default() });
    assert!(failed.is_empty());
    parses(&out);
    let cover = squeeze(&text_of(&out, 0));
    assert!(cover.contains("机密档案") && !cover.contains('?'), "{cover}");
    assert!(squeeze(&text_of(&out, 1)).contains("起诉书"));
}
