//! Text the standard fonts can't show (Chinese, Japanese, Korean, Greek,
//! Cyrillic…) in what the editor draws: a font that has its characters,
//! given by the app, embedded as a Type0 font (subset, Identity-H, with a
//! ToUnicode map so the text can still be copied and searched). Text
//! WinAnsi can show keeps Helvetica, as before.

use std::cell::RefCell;
use std::sync::{Arc, RwLock};

use apex_pdf::EmbedFont;

use super::appearance::{self as ap, HELV, HELV_BOLD};
use super::{PdfDoc, deflate};
use crate::pdf::obj::{Dict, Obj};

/// Font resource name of the embedded font.
pub const UNI: &str = "ApxU";

type Source = dyn Fn(&str) -> Vec<(Arc<[u8]>, u32)> + Send + Sync;

static SOURCE: RwLock<Option<Arc<Source>>> = RwLock::new(None);

/// Sets where fonts come from for text the standard fonts can't show:
/// fonts (bytes and face index) that may have its characters, best first.
pub fn set_font_source(f: impl Fn(&str) -> Vec<(Arc<[u8]>, u32)> + Send + Sync + 'static) {
    if let Ok(mut s) = SOURCE.write() {
        *s = Some(Arc::new(f));
    }
}

/// Whether Helvetica in WinAnsi lacks `c`.
fn outside(c: char) -> bool {
    c >= ' ' && c != '?' && ap::win_ansi(c) == b'?'
}

/// Whether `text` has characters Helvetica in WinAnsi can't show.
pub fn needs_font(text: &str) -> bool {
    text.chars().any(outside)
}

/// The font text is drawn with: Helvetica, or an embedded font.
pub struct TextFont {
    /// The font and the object number its Type0 font goes in.
    uni: Option<(RefCell<EmbedFont>, u32)>,
}

impl TextFont {
    pub fn helvetica() -> TextFont {
        TextFont { uni: None }
    }

    /// The font for `text`: Helvetica when it can show it all, else the
    /// font from the source that has most of its characters (Helvetica,
    /// with "?", when there is none). Call `finish` once all is drawn.
    pub fn for_text(doc: &mut PdfDoc, text: &str) -> TextFont {
        if !needs_font(text) {
            return TextFont::helvetica();
        }
        let Some(src) = SOURCE.read().ok().and_then(|s| s.clone()) else { return TextFont::helvetica() };
        let mut wanted: Vec<char> = text.chars().filter(|&c| outside(c)).collect();
        wanted.sort_unstable();
        wanted.dedup();
        let mut best: Option<(usize, EmbedFont)> = None;
        for (data, index) in src(text) {
            let Some(f) = EmbedFont::new(data, index) else { continue };
            let have = wanted.iter().filter(|&&c| f.has_char(c)).count();
            if have > best.as_ref().map_or(0, |b| b.0) {
                let all = have == wanted.len();
                best = Some((have, f));
                if all {
                    break;
                }
            }
        }
        match best {
            Some((_, f)) => TextFont { uni: Some((RefCell::new(f), doc.add(Obj::Null))) },
            None => TextFont::helvetica(),
        }
    }

    pub fn embedded(&self) -> bool {
        self.uni.is_some()
    }

    /// The font's resource name (the embedded font has no bold).
    pub fn name(&self, bold: bool) -> &'static str {
        match (&self.uni, bold) {
            (Some(_), _) => UNI,
            (None, true) => HELV_BOLD,
            (None, false) => HELV,
        }
    }

    /// Width of `s` at `size`.
    pub fn width(&self, s: &str, bold: bool, size: f64) -> f64 {
        match &self.uni {
            Some((f, _)) => {
                let f = f.borrow();
                s.chars().map(|c| f.advance(c) as f64).sum::<f64>() * size / 1000.0
            }
            None => ap::width(s, bold, size),
        }
    }

    /// `s` as a string operand of this font.
    pub fn string(&self, s: &str) -> String {
        match &self.uni {
            Some((f, _)) => {
                let mut f = f.borrow_mut();
                let hex: String = s.chars().map(|c| format!("{:04X}", f.code(c).0)).collect();
                format!("<{hex}>")
            }
            None => ap::string(s),
        }
    }

    /// `text` broken into lines of at most `w` wide.
    pub fn wrap(&self, text: &str, w: f64, size: f64, bold: bool) -> Vec<String> {
        ap::wrap_by(text, w, &|s| self.width(s, bold, size))
    }

    /// A reference to the embedded font.
    pub fn reference(&self) -> Option<Obj> {
        self.uni.as_ref().map(|u| Obj::Ref(u.1, 0))
    }

    /// Adds the embedded font to `res`'s fonts, under `UNI`.
    pub fn add_to(&self, doc: &PdfDoc, res: &mut Dict) {
        let Some(r) = self.reference() else { return };
        let mut fonts = doc.key_dict(res, "Font").unwrap_or_default();
        fonts.set(UNI, r);
        res.set("Font", Obj::Dict(fonts));
    }

    /// Writes the embedded font, subset to the text drawn with it.
    pub fn finish(self, doc: &mut PdfDoc) {
        let Some((f, at)) = self.uni else { return };
        let p = f.into_inner().parts();
        let num = |v: f32| Obj::num_of(ap::round(v as f64));
        let mut file = Dict::default();
        if p.cff {
            file.set("Subtype", Obj::name_of("OpenType"));
        } else {
            file.set("Length1", Obj::Int(p.program.len() as i64));
        }
        let file = doc.add(deflate(file, &p.program));
        let desc = doc.add(Obj::Dict(Dict::of(vec![
            ("Type", Obj::name_of("FontDescriptor")),
            ("FontName", Obj::name_of(&p.base_font)),
            ("Flags", Obj::Int(p.flags as i64)),
            ("FontBBox", Obj::Array(p.bbox.iter().map(|v| num(*v)).collect())),
            ("ItalicAngle", num(p.italic_angle)),
            ("Ascent", num(p.ascent)),
            ("Descent", num(p.descent)),
            ("CapHeight", num(p.cap_height)),
            ("StemV", num(p.stem_v)),
            (if p.cff { "FontFile3" } else { "FontFile2" }, Obj::Ref(file, 0)),
        ])));
        let mut w = Vec::new();
        for (first, ws) in &p.widths {
            w.push(Obj::Int(*first as i64));
            w.push(Obj::Array(ws.iter().map(|v| num(*v)).collect()));
        }
        let mut cid = Dict::of(vec![
            ("Type", Obj::name_of("Font")),
            ("Subtype", Obj::name_of(if p.cff { "CIDFontType0" } else { "CIDFontType2" })),
            ("BaseFont", Obj::name_of(&p.base_font)),
            (
                "CIDSystemInfo",
                Obj::Dict(Dict::of(vec![("Registry", Obj::Str(b"Adobe".to_vec())), ("Ordering", Obj::Str(b"Identity".to_vec())), ("Supplement", Obj::Int(0))])),
            ),
            ("FontDescriptor", Obj::Ref(desc, 0)),
            ("DW", Obj::Int(1000)),
            ("W", Obj::Array(w)),
        ]);
        if let Some(map) = &p.cid_to_gid {
            let m = doc.add(deflate(Dict::default(), map));
            cid.set("CIDToGIDMap", Obj::Ref(m, 0));
        }
        let cid = doc.add(Obj::Dict(cid));
        let tounicode = doc.add(deflate(Dict::default(), p.to_unicode.as_bytes()));
        doc.set(
            at,
            Obj::Dict(Dict::of(vec![
                ("Type", Obj::name_of("Font")),
                ("Subtype", Obj::name_of("Type0")),
                ("BaseFont", Obj::name_of(&p.base_font)),
                ("Encoding", Obj::name_of("Identity-H")),
                ("DescendantFonts", Obj::Array(vec![Obj::Ref(cid, 0)])),
                ("ToUnicode", Obj::Ref(tounicode, 0)),
            ])),
        );
    }
}
