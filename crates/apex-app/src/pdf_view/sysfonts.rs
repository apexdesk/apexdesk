//! System fonts for the text of PDFs that don't embed their fonts, when
//! pages are drawn without pdfium: metric-compatible faces for the
//! standard 14 fonts, the family the PDF names if installed, or a sans,
//! serif or monospace face like it.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use apex_io::pdf::Style;

/// Faces of each family (lowercase): regular, bold, italic, bold italic.
type Families = BTreeMap<String, [Option<(PathBuf, u32)>; 4]>;

fn families() -> &'static Families {
    static FAMS: OnceLock<Families> = OnceLock::new();
    FAMS.get_or_init(|| {
        let mut paths = Vec::new();
        for d in crate::fonts::font_dirs() {
            crate::fonts::scan(&d, 4, &mut paths);
        }
        paths.sort();
        let mut out: Families = BTreeMap::new();
        for p in paths {
            for f in crate::fonts::read_faces(&p) {
                let slot = (f.weight >= 600) as usize + 2 * f.italic as usize;
                let e = out.entry(f.family.to_lowercase()).or_default();
                // The weight nearest to regular (400) or bold (700).
                if e[slot].is_none() || matches!(f.weight, 400 | 700) {
                    e[slot] = Some((f.path.clone(), f.index));
                }
            }
        }
        out
    })
}

fn bytes(path: &PathBuf) -> Option<Arc<[u8]>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Arc<[u8]>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(b) = cache.lock().ok()?.get(path) {
        return Some(b.clone());
    }
    let b: Arc<[u8]> = Arc::from(apex_fs::read(path).ok()?);
    if let Ok(mut c) = cache.lock() {
        c.insert(path.clone(), b.clone());
    }
    Some(b)
}

const SANS: &[&str] = &["liberation sans", "arimo", "arial", "nimbus sans", "helvetica", "dejavu sans", "noto sans"];
const SERIF: &[&str] = &["liberation serif", "tinos", "times new roman", "nimbus roman", "dejavu serif", "noto serif"];
const MONO: &[&str] = &["liberation mono", "cousine", "courier new", "nimbus mono ps", "dejavu sans mono", "noto sans mono"];
/// CJK fonts of each region (Linux, Windows then macOS names): sans
/// serif, then serif ones. Simplified Chinese, Traditional, Japanese, Korean.
const CJK_SANS: [&[&str]; 4] = [
    &["noto sans cjk sc", "source han sans sc", "source han sans cn", "wenquanyi zen hei", "wenquanyi micro hei", "droid sans fallback", "microsoft yahei", "dengxian", "simhei", "pingfang sc", "heiti sc", "hiragino sans gb", "stheiti"],
    &["noto sans cjk tc", "noto sans cjk hk", "source han sans tc", "source han sans hk", "microsoft jhenghei", "pingfang tc", "pingfang hk", "heiti tc"],
    &["noto sans cjk jp", "source han sans", "source han sans jp", "ipagothic", "takao gothic", "yu gothic", "meiryo", "ms gothic", "hiragino sans", "hiragino kaku gothic pron"],
    &["noto sans cjk kr", "source han sans kr", "source han sans k", "nanumgothic", "un dotum", "malgun gothic", "gulim", "apple sd gothic neo"],
];
const CJK_SERIF_FONTS: [&[&str]; 4] = [
    &["noto serif cjk sc", "source han serif sc", "ar pl uming cn", "simsun", "nsimsun", "songti sc", "stsong"],
    &["noto serif cjk tc", "source han serif tc", "ar pl uming tw", "pmingliu", "mingliu", "songti tc"],
    &["noto serif cjk jp", "source han serif", "source han serif jp", "ipamincho", "ms mincho", "yu mincho", "hiragino mincho pron"],
    &["noto serif cjk kr", "source han serif kr", "un batang", "batang", "applemyungjo"],
];
const CJK_NAMES: &[&str] = &["ming", "song", "hei", "gothic", "mincho", "kai", "batang", "gulim", "dotum", "kozmin", "kozgo", "heisei", "msung", "mhei", "hysmyeongjo", "hygothic", "simsun", "simhei", "fangsong", "ryumin", "gothicbbb", "sun-extb", "malgun", "meiryo", "yugoth", "pmingliu", "mingliu"];

const CJK_SERIF: &[&str] = &["ming", "song", "mincho", "ryumin", "kozmin", "batang", "simsun", "fangsong", "msung", "hysmyeongjo"];

/// The region of a CJK font (0 Simplified Chinese, 1 Traditional, 2
/// Japanese, 3 Korean) by its name, or the CMap a composite font's name
/// ends in (STSong-Light-UniGB-UCS2-H), if it says.
fn region(name: &str) -> Option<usize> {
    let words: Vec<&str> = name.split([' ', '-', '_', ',']).collect();
    let has = |l: &[&str]| l.iter().any(|k| name.contains(k));
    let word = |l: &[&str]| l.iter().any(|k| words.contains(k));
    if word(&["sc", "cn", "hans", "gb"]) || has(&["unigb", "gbk", "gbpc", "gbt", "gb1", "gb2312", "hiragino sans gb"]) {
        Some(0)
    } else if word(&["tc", "tw", "hk", "hant"]) || has(&["cns", "big5", "b5pc", "etenms", "hkscs", "ming", "msung", "mhei", "jhenghei", "dfkai", "kaiu"]) {
        Some(1)
    } else if word(&["kr", "ks"]) || has(&["uniks", "ksc", "kscms", "uhc", "batang", "gulim", "dotum", "gungsuh", "malgun", "myeongjo", "myungjo", "hygothic", "nanum", "sd gothic"]) {
        Some(3)
    } else if word(&["jp", "ja"]) || has(&["unijis", "rksj", "90ms", "jis", "mincho", "gothic", "kozmin", "kozgo", "ryumin", "heisei", "meiryo", "yugoth", "hiragino", "osaka"]) {
        Some(2)
    } else if has(&["simsun", "simhei", "song", "hei", "kai", "fangsong", "yahei", "dengxian", "deng xian"]) {
        Some(0)
    } else {
        None
    }
}

/// CJK fonts to try for a font named `name`: its region's (Simplified
/// Chinese when it doesn't say) of its look first, then the other regions'.
fn cjk_fonts(name: &str, serif: bool) -> Vec<String> {
    let first = region(name).unwrap_or(0);
    let order = std::iter::once(first).chain((0..4).filter(|r| *r != first));
    let mut out = Vec::new();
    for r in order {
        let (a, b) = if serif { (CJK_SERIF_FONTS[r], CJK_SANS[r]) } else { (CJK_SANS[r], CJK_SERIF_FONTS[r]) };
        out.extend(a.iter().chain(b).map(|s| s.to_string()));
    }
    out
}

/// The system font for a PDF font: its file's bytes and the face's index.
pub fn font(style: &Style, base: &str) -> Option<(Arc<[u8]>, u32)> {
    let fams = families();
    let name = base.split_once('+').filter(|(t, _)| t.len() == 6).map_or(base, |(_, r)| r).to_ascii_lowercase();
    let name = name.replace(['-', ',', '_'], " ");
    let mut want: Vec<String> = Vec::new();
    // The standard 14: URW's clones of them first (the shapes, as pdfium's
    // own fonts have them), then fonts with their widths.
    let std14: Option<&[&str]> = if name.starts_with("helvetica") {
        Some(&["nimbus sans", "liberation sans", "arimo", "arial", "dejavu sans"])
    } else if name.starts_with("arial") {
        Some(SANS)
    } else if name.starts_with("times") {
        Some(&["nimbus roman", "liberation serif", "tinos", "times new roman", "dejavu serif"])
    } else if name.starts_with("courier") {
        Some(&["nimbus mono ps", "liberation mono", "cousine", "courier new", "dejavu sans mono"])
    } else if name.starts_with("symbol") {
        Some(&["standard symbols ps", "symbol", "opensymbol"])
    } else if name.contains("dingbats") {
        Some(&["d050000l", "dingbats", "opensymbol"])
    } else {
        None
    };
    match std14 {
        Some(list) => {
            // The family itself first (Arial, Times New Roman): composite
            // fonts reach its glyphs by number.
            let fam = style.family.to_lowercase();
            if name.replace(' ', "").starts_with(&fam.replace(' ', "")) {
                want.push(fam);
            }
            want.extend(list.iter().map(|s| s.to_string()));
        }
        None => {
            want.push(style.family.to_lowercase());
            match style.family.to_lowercase().as_str() {
                "calibri" => want.push("carlito".into()),
                "cambria" => want.push("caladea".into()),
                _ => {}
            }
            if CJK_NAMES.iter().any(|c| name.contains(c)) || !base.is_ascii() {
                // Mincho, Ming and Song faces are serif.
                let serif = CJK_SERIF.iter().any(|c| name.contains(c)) || style.serif;
                want.extend(cjk_fonts(&format!("{name} {}", style.family.to_lowercase()), serif));
            }
            let list = if style.mono {
                MONO
            } else if style.serif {
                SERIF
            } else {
                SANS
            };
            want.extend(list.iter().map(|s| s.to_string()));
        }
    }
    let slot = style.bold as usize + 2 * style.italic as usize;
    for w in &want {
        let Some(faces) = fams.get(w) else { continue };
        // The style asked for, else the closest one there is.
        let pick = faces[slot].as_ref().or(faces[slot & 1].as_ref()).or(faces[0].as_ref()).or(faces.iter().flatten().next());
        if let Some((p, i)) = pick
            && let Some(b) = bytes(p)
        {
            return Some((b, *i));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cjk_region_of_names() {
        assert_eq!(region("stsong light unigb ucs2 h"), Some(0));
        assert_eq!(region("simsun"), Some(0));
        assert_eq!(region("msung light unicns ucs2 h"), Some(1));
        assert_eq!(region("pmingliu"), Some(1));
        assert_eq!(region("kozminpr6n regular unijis ucs2 h"), Some(2));
        assert_eq!(region("ms gothic"), Some(2));
        assert_eq!(region("hysmyeongjo medium uniks ucs2 h"), Some(3));
        assert_eq!(region("malgun gothic"), Some(3));
        assert_eq!(region("arialunicodems"), None);
        // Simplified Chinese first when the name doesn't say.
        let any = cjk_fonts("xyz", false);
        assert_eq!(any[0], "noto sans cjk sc");
        assert!(any.contains(&"microsoft yahei".to_string()) && any.contains(&"apple sd gothic neo".to_string()));
        assert_eq!(cjk_fonts("mingliu", true)[0], "noto serif cjk tc");
        assert_eq!(cjk_fonts("ms mincho", true)[0], "noto serif cjk jp");
    }
}
