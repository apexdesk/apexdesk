//! Citations and bibliographies: the document's sources, how citations
//! (CITATION fields) show them, and the entries of a bibliography.

use std::collections::HashMap;

use crate::{Document, FieldKind};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SourceKind {
    #[default]
    Book,
    Article,
    Web,
    Report,
    Other,
    /// A chapter (or a part) of a book: the book in `book_title`.
    Chapter,
    /// A paper in the proceedings of a conference (`book_title`).
    Conference,
    /// A thesis: its type ("Doctoral dissertation") in `journal`, the
    /// university in `publisher`.
    Thesis,
}

impl SourceKind {
    pub const ALL: [SourceKind; 8] = [SourceKind::Book, SourceKind::Chapter, SourceKind::Article, SourceKind::Conference, SourceKind::Report, SourceKind::Thesis, SourceKind::Web, SourceKind::Other];

    /// Its name in files.
    pub fn key(self) -> &'static str {
        match self {
            SourceKind::Book => "book",
            SourceKind::Article => "article",
            SourceKind::Web => "web",
            SourceKind::Report => "report",
            SourceKind::Other => "other",
            SourceKind::Chapter => "chapter",
            SourceKind::Conference => "conference",
            SourceKind::Thesis => "thesis",
        }
    }

    pub fn from_key(s: &str) -> SourceKind {
        SourceKind::ALL.into_iter().find(|k| k.key() == s).unwrap_or_default()
    }

    /// A part of something bigger (a book, proceedings) named in
    /// `book_title`.
    pub fn in_book(self) -> bool {
        matches!(self, SourceKind::Chapter | SourceKind::Conference)
    }
}

/// A source that citations refer to by its tag.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Source {
    pub tag: String,
    pub kind: SourceKind,
    /// People as "Last, First", separated by ";" (or one organization).
    pub authors: String,
    pub title: String,
    pub year: String,
    pub city: String,
    /// The publisher; the institution of a report, the university of a
    /// thesis.
    pub publisher: String,
    /// Journal (articles), site name (web pages) or the type of a thesis.
    pub journal: String,
    pub volume: String,
    pub pages: String,
    pub url: String,
    /// Editors, as the authors.
    pub editors: String,
    /// "2" (the 2nd edition) or as written ("Rev. ed.").
    pub edition: String,
    /// The issue of a journal; the number of a report.
    pub issue: String,
    /// The book a chapter is in, the proceedings a paper is in.
    pub book_title: String,
    /// "10.1000/xyz" (shown as https://doi.org/10.1000/xyz).
    pub doi: String,
    /// When a web page was read, as written ("2024-05-01").
    pub accessed: String,
}

/// How citations and bibliographies are written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CiteStyle {
    #[default]
    Apa,
    Mla,
    /// Numbered in the order of first citation.
    Ieee,
    /// Chicago author-date: "(Doe and Roe 2020)".
    ChicagoAuthorDate,
    /// Chicago notes and bibliography: citations go in footnotes, in the
    /// note form "John Doe, *Title* (City: Publisher, 2020)."
    ChicagoNotes,
    /// Vancouver (NLM, ICMJE): numbered "(1)" in the order of first
    /// citation; "Doe JP, Roe A. Title. City: Publisher; 2020."
    Vancouver,
    /// Harvard (Cite Them Right): "(Doe and Roe, 2020)"; "Doe, J.P. and
    /// Roe, A. (2020) *Title*. City: Publisher."
    Harvard,
}

impl CiteStyle {
    pub const ALL: [CiteStyle; 7] = [CiteStyle::Apa, CiteStyle::Mla, CiteStyle::Ieee, CiteStyle::ChicagoAuthorDate, CiteStyle::ChicagoNotes, CiteStyle::Vancouver, CiteStyle::Harvard];

    pub fn name(self) -> &'static str {
        match self {
            CiteStyle::Apa => "APA",
            CiteStyle::Mla => "MLA",
            CiteStyle::Ieee => "IEEE",
            CiteStyle::ChicagoAuthorDate => "Chicago (author-date)",
            CiteStyle::ChicagoNotes => "Chicago (notes)",
            CiteStyle::Vancouver => "Vancouver",
            CiteStyle::Harvard => "Harvard",
        }
    }

    /// Sources are numbered in the order of first citation.
    pub fn numbered(self) -> bool {
        matches!(self, CiteStyle::Ieee | CiteStyle::Vancouver)
    }

    /// Citations go in footnotes.
    pub fn in_notes(self) -> bool {
        self == CiteStyle::ChicagoNotes
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Bibliography {
    pub sources: Vec<Source>,
    pub style: CiteStyle,
}

impl Bibliography {
    pub fn source(&self, tag: &str) -> Option<&Source> {
        self.sources.iter().find(|s| s.tag.eq_ignore_ascii_case(tag))
    }

    /// A tag not used yet, from the first author and the year ("Doe20").
    pub fn new_tag(&self, s: &Source) -> String {
        let last: String = s.creators().0.first().map_or("Src".into(), |p| p.0.clone()).chars().filter(|c| c.is_alphanumeric()).take(8).collect();
        let yy: String = s.year.chars().filter(char::is_ascii_digit).collect();
        let base = format!("{}{}", if last.is_empty() { "Src" } else { &last }, &yy[yy.len().saturating_sub(2)..]);
        let mut tag = base.clone();
        let mut n = 0;
        while self.source(&tag).is_some() {
            tag = format!("{base}{}", (b'a' + (n % 26) as u8) as char);
            n += 1;
        }
        tag
    }
}

/// A piece of formatted text: italic or not.
pub type Piece = (String, bool);

/// Pieces of an entry, adjacent ones of the same look joined.
#[derive(Default)]
struct Out(Vec<Piece>);

impl Out {
    fn push(&mut self, s: &str, it: bool) {
        if s.is_empty() {
            return;
        }
        match self.0.last_mut() {
            Some(l) if l.1 == it => l.0.push_str(s),
            _ => self.0.push((s.to_string(), it)),
        }
    }

    /// Plain text.
    fn t(&mut self, s: &str) {
        self.push(s, false);
    }

    /// Italic text.
    fn i(&mut self, s: &str) {
        self.push(s, true);
    }

    /// ". ", or just " " after a period ("2nd ed." + " Madrid").
    fn stop(&mut self) {
        let dotted = self.0.last().is_some_and(|l| l.0.ends_with('.'));
        self.t(if dotted { " " } else { ". " });
    }

    /// Ends with `s` in place of the final period ("…, 2020" + ", doi: x.").
    fn end_with(&mut self, s: &str) {
        if let Some(l) = self.0.last_mut()
            && !l.1
            && l.0.ends_with('.')
        {
            l.0.pop();
        }
        self.t(s);
    }

    fn done(mut self) -> Vec<Piece> {
        while let Some(l) = self.0.last_mut() {
            let t = l.0.trim_end().len();
            l.0.truncate(t);
            if !l.0.is_empty() {
                break;
            }
            self.0.pop();
        }
        self.0
    }
}

fn people_of(s: &str) -> Vec<(String, String)> {
    s.split(';')
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .map(|a| match a.split_once(',') {
            Some((l, f)) => (l.trim().to_string(), f.trim().to_string()),
            None => (a.to_string(), String::new()),
        })
        .collect()
}

/// Ends with a period (unless it ends with one, "?" or "!").
fn dot(s: &str) -> String {
    if s.is_empty() || s.ends_with(['.', '?', '!']) { s.to_string() } else { format!("{s}.") }
}

/// "John Paul" as "J. P."
fn initials(f: &str) -> String {
    f.split_whitespace().map(|w| format!("{}.", w.chars().next().unwrap_or(' '))).collect::<Vec<_>>().join(" ")
}

/// "First Last".
fn first_last((l, f): &(String, String)) -> String {
    if f.is_empty() { l.clone() } else { format!("{f} {l}") }
}

/// "a", "a and b", "a, b, and c" (`two_comma`: "a, and b" too).
fn join(v: Vec<String>, and: &str, two_comma: bool) -> String {
    match v.len() {
        0 => String::new(),
        1 => v[0].clone(),
        2 if !two_comma => format!("{} {and} {}", v[0], v[1]),
        n => format!("{}, {and} {}", v[..n - 1].join(", "), v[n - 1]),
    }
}

/// "a", "a and b", "a, b and c" (no comma before "and").
fn join_plain(v: Vec<String>, and: &str) -> String {
    match v.len() {
        0 => String::new(),
        1 => v[0].clone(),
        n => format!("{} {and} {}", v[..n - 1].join(", "), v[n - 1]),
    }
}

/// 1st, 2nd, 3rd, 4th, 11th…
fn ordinal(n: u32) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// The pieces given, in parentheses: " (a, b)"; nothing when none.
fn paren(v: &[String]) -> String {
    let v: Vec<&str> = v.iter().map(|x| x.as_str()).filter(|x| !x.is_empty()).collect();
    if v.is_empty() { String::new() } else { format!(" ({})", v.join(", ")) }
}

impl Source {
    /// The authors as (last, first) names; an organization has no first name.
    pub fn people(&self) -> Vec<(String, String)> {
        people_of(&self.authors)
    }

    /// The editors as (last, first) names.
    pub fn editor_people(&self) -> Vec<(String, String)> {
        people_of(&self.editors)
    }

    /// Who a citation names: the authors, else the editors (true).
    pub fn creators(&self) -> (Vec<(String, String)>, bool) {
        let p = self.people();
        if p.is_empty() { (self.editor_people(), true) } else { (p, false) }
    }

    /// The authors in a citation: "Doe", "Doe & Roe", "Doe et al."
    fn cite_names(&self, and: &str) -> String {
        let p = self.creators().0;
        match p.len() {
            0 => String::new(),
            1 => p[0].0.clone(),
            2 => format!("{} {and} {}", p[0].0, p[1].0),
            _ => format!("{} et al.", p[0].0),
        }
    }

    fn year_or_nd(&self) -> String {
        self.year_or("n.d.")
    }

    fn year_or(&self, none: &str) -> String {
        if self.year.trim().is_empty() { none.into() } else { self.year.trim().to_string() }
    }

    /// The DOI as a link, else the URL.
    pub fn link(&self) -> String {
        let d = self.doi.trim();
        let d = d.trim_start_matches("https://doi.org/").trim_start_matches("http://dx.doi.org/").trim_start_matches("doi:").trim();
        if d.is_empty() { self.url.trim().to_string() } else { format!("https://doi.org/{d}") }
    }

    /// "2nd ed." (`abbr`: "ed.", "edn") of a numbered edition, else the
    /// edition as written; empty for the first or none.
    fn edition_text(&self, abbr: &str) -> String {
        let e = self.edition.trim();
        match e.parse::<u32>() {
            Ok(0 | 1) => String::new(),
            Ok(n) => format!("{} {abbr}", ordinal(n)),
            _ => e.to_string(),
        }
    }

    /// The type of a thesis, or `none` when not given.
    fn thesis_type(&self, none: &str) -> String {
        let t = self.journal.trim();
        if t.is_empty() { none.to_string() } else { t.to_string() }
    }

    /// The citation as shown in the text; `number` for numbered styles.
    pub fn citation(&self, style: CiteStyle, number: usize) -> String {
        let who = |and: &str| {
            let n = self.cite_names(and);
            if n.is_empty() { self.title.clone() } else { n }
        };
        match style {
            CiteStyle::Apa => format!("({}, {})", who("&"), self.year_or_nd()),
            CiteStyle::Mla => format!("({})", who("and")),
            CiteStyle::Ieee => format!("[{number}]"),
            CiteStyle::ChicagoAuthorDate => format!("({} {})", who("and"), self.year_or_nd()),
            CiteStyle::ChicagoNotes => self.note_form().into_iter().map(|p| p.0).collect(),
            CiteStyle::Vancouver => format!("({number})"),
            CiteStyle::Harvard => {
                let p = self.creators().0;
                let who = match p.len() {
                    0 => self.title.clone(),
                    1 => p[0].0.clone(),
                    2 => format!("{} and {}", p[0].0, p[1].0),
                    3 => format!("{}, {} and {}", p[0].0, p[1].0, p[2].0),
                    _ => format!("{} et al.", p[0].0),
                };
                format!("({who}, {})", self.year_or("no date"))
            }
        }
    }

    fn place(&self) -> String {
        match (self.city.trim(), self.publisher.trim()) {
            ("", "") => String::new(),
            (c, "") => c.to_string(),
            ("", p) => p.to_string(),
            (c, p) => format!("{c}: {p}"),
        }
    }

    /// "City: Publisher, 2020" or what of it there is.
    fn place_year(&self, year: &str) -> String {
        let place = self.place();
        if place.is_empty() { year.to_string() } else { format!("{place}, {year}") }
    }

    /// Non-empty parts.
    fn some(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|x| x.trim()).filter(|x| !x.is_empty()).map(String::from).collect()
    }

    /// The note form of Chicago notes and bibliography: "John Doe and Ann
    /// Roe, *Title* (City: Publisher, 2020)."
    pub fn note_form(&self) -> Vec<Piece> {
        let mut o = Out::default();
        let (people, eds) = self.creators();
        let names: Vec<String> = people.iter().map(first_last).collect();
        let mut names = match names.len() {
            0 => String::new(),
            1 => names[0].clone(),
            2 => format!("{} and {}", names[0], names[1]),
            3 => format!("{}, {}, and {}", names[0], names[1], names[2]),
            _ => format!("{} et al.", names[0]),
        };
        if eds && !names.is_empty() {
            names.push_str(if people.len() > 1 { ", eds." } else { ", ed." });
        }
        if !names.is_empty() {
            o.t(&format!("{names}, "));
        }
        let year = self.year_or_nd();
        match self.kind {
            SourceKind::Article => {
                o.t(&format!("\u{201C}{},\u{201D} ", self.title));
                o.i(&self.journal);
                o.t(format!(" {}", self.volume).trim_end());
                if !self.issue.is_empty() {
                    o.t(&format!(", no. {}", self.issue));
                }
                o.t(&format!(" ({year})"));
                if !self.pages.is_empty() {
                    o.t(&format!(": {}", self.pages));
                }
                o.t(".");
            }
            SourceKind::Chapter | SourceKind::Conference => {
                o.t(&format!("\u{201C}{},\u{201D} in ", self.title));
                o.i(&self.book_title);
                if !eds && !self.editors.is_empty() {
                    o.t(&format!(", ed. {}", join(self.editor_people().iter().map(first_last).collect(), "and", false)));
                }
                o.t(&format!(" ({})", self.place_year(&year)));
                if !self.pages.is_empty() {
                    o.t(&format!(", {}", self.pages));
                }
                o.t(".");
            }
            SourceKind::Thesis => {
                o.t(&format!("\u{201C}{}\u{201D} ({}).", self.title, Self::some(&[&self.thesis_type("PhD diss."), &self.publisher, &year]).join(", ")));
            }
            SourceKind::Web => {
                o.t(&format!("\u{201C}{},\u{201D} ", self.title));
                if !self.journal.is_empty() {
                    o.t(&format!("{}, ", self.journal));
                }
                o.t(&year);
                if !self.url.is_empty() {
                    o.t(&format!(", {}", self.url));
                }
                o.t(".");
            }
            _ => {
                o.i(&self.title);
                let ed = self.edition_text("ed.");
                if !ed.is_empty() {
                    o.t(&format!(", {ed}"));
                }
                o.t(&format!(" ({}).", self.place_year(&year)));
            }
        }
        o.done()
    }

    /// The bibliography entry.
    pub fn entry(&self, style: CiteStyle, number: usize) -> Vec<Piece> {
        match style {
            CiteStyle::Apa => self.apa_entry(),
            CiteStyle::Mla => self.mla_entry(),
            CiteStyle::Ieee => self.ieee_entry(number),
            CiteStyle::ChicagoAuthorDate => self.chicago_entry(true),
            CiteStyle::ChicagoNotes => self.chicago_entry(false),
            CiteStyle::Vancouver => self.vancouver_entry(number),
            CiteStyle::Harvard => self.harvard_entry(),
        }
    }

    /// APA: "Doe, J. P., & Roe, A. (2020). *Title* (2nd ed.). City: Publisher."
    fn apa_entry(&self) -> Vec<Piece> {
        let mut o = Out::default();
        let (people, eds) = self.creators();
        let mut names = join(people.iter().map(|(l, f)| if f.is_empty() { l.clone() } else { format!("{l}, {}", initials(f)) }).collect(), "&", true);
        if eds && !names.is_empty() {
            names.push_str(if people.len() > 1 { " (Eds.)" } else { " (Ed.)" });
        }
        let plain_title = self.kind == SourceKind::Article || self.kind.in_book();
        // What goes after an italic title.
        let after = match self.kind {
            SourceKind::Report if !self.issue.is_empty() => format!(" (Report No. {})", self.issue),
            SourceKind::Thesis => format!(" [{}]", Self::some(&[&self.thesis_type("Doctoral dissertation"), &self.publisher]).join(", ")),
            SourceKind::Book | SourceKind::Other | SourceKind::Report => paren(&[self.edition_text("ed.")]),
            _ => String::new(),
        };
        let title = |o: &mut Out| {
            if plain_title {
                o.t(&format!("{} ", dot(&self.title)));
            } else {
                o.i(&self.title);
                o.t(&after);
                o.t(". ");
            }
        };
        if names.is_empty() {
            title(&mut o);
        } else {
            o.t(&format!("{} ", dot(&names)));
        }
        o.t(&format!("({}). ", self.year_or_nd()));
        if !names.is_empty() {
            title(&mut o);
        }
        let place = self.place();
        match self.kind {
            SourceKind::Article => {
                o.i(&self.journal);
                if !self.volume.is_empty() {
                    o.t(", ");
                    o.i(&self.volume);
                }
                if !self.issue.is_empty() {
                    o.t(&format!("({})", self.issue));
                }
                if !self.pages.is_empty() {
                    o.t(&format!(", {}", self.pages));
                }
                o.t(".");
            }
            SourceKind::Chapter | SourceKind::Conference => {
                o.t("In ");
                let ed = self.editor_people();
                if !eds && !ed.is_empty() {
                    let n = join(ed.iter().map(|(l, f)| if f.is_empty() { l.clone() } else { format!("{} {l}", initials(f)) }).collect(), "&", false);
                    o.t(&format!("{n} ({}), ", if ed.len() > 1 { "Eds." } else { "Ed." }));
                }
                o.i(&self.book_title);
                let pages = if self.pages.is_empty() { String::new() } else { format!("pp. {}", self.pages) };
                o.t(&paren(&[self.edition_text("ed."), pages]));
                o.t(". ");
                o.t(&dot(&place));
            }
            SourceKind::Web => {
                if !self.url.is_empty() {
                    if self.accessed.trim().is_empty() {
                        o.t(&format!("Retrieved from {}", self.url));
                    } else {
                        o.t(&format!("Retrieved {}, from {}", self.accessed.trim(), self.url));
                    }
                }
            }
            SourceKind::Thesis => {}
            _ => o.t(&dot(&place)),
        }
        let link = self.link();
        if self.kind != SourceKind::Web && !link.is_empty() {
            o.t(&format!(" {link}"));
        }
        o.done()
    }

    /// MLA: "Doe, John Paul, and Ann Roe. *Title*. City: Publisher, 2020."
    fn mla_entry(&self) -> Vec<Piece> {
        let mut o = Out::default();
        let (people, eds) = self.creators();
        let names: Vec<String> = people.iter().enumerate().map(|(i, (l, f))| if f.is_empty() { l.clone() } else if i == 0 { format!("{l}, {f}") } else { format!("{f} {l}") }).collect();
        let mut names = if names.len() > 2 { format!("{}, et al", names[0]) } else { join(names, "and", true) };
        if eds && !names.is_empty() {
            names.push_str(if people.len() > 1 { ", editors" } else { ", editor" });
        }
        if !names.is_empty() {
            o.t(&format!("{} ", dot(&names)));
        }
        let year = self.year_or_nd();
        let place = self.place();
        match self.kind {
            SourceKind::Article => {
                o.t(&format!("\u{201C}{}\u{201D} ", dot(&self.title)));
                o.i(&self.journal);
                let vol = if self.issue.is_empty() { self.volume.clone() } else { format!("{}.{}", self.volume, self.issue) };
                o.t(format!(" {vol}").trim_end());
                o.t(&format!(" ({year})"));
                if !self.pages.is_empty() {
                    o.t(&format!(": {}", self.pages));
                }
                o.t(".");
            }
            SourceKind::Chapter | SourceKind::Conference => {
                o.t(&format!("\u{201C}{}\u{201D} ", dot(&self.title)));
                o.i(&self.book_title);
                if !eds && !self.editors.is_empty() {
                    o.t(&format!(", edited by {}", join(self.editor_people().iter().map(first_last).collect(), "and", false)));
                }
                for x in [self.edition_text("ed."), place, year] {
                    if !x.is_empty() {
                        o.t(&format!(", {x}"));
                    }
                }
                if !self.pages.is_empty() {
                    o.t(&format!(", pp. {}", self.pages));
                }
                o.t(".");
            }
            SourceKind::Web => {
                o.i(&self.title);
                o.t(". ");
                if !self.journal.is_empty() {
                    o.t(&format!("{}, ", self.journal));
                }
                o.t(&format!("{year}."));
                if !self.url.is_empty() {
                    o.t(&format!(" <{}>.", self.url));
                }
                if !self.accessed.trim().is_empty() {
                    o.t(&format!(" Accessed {}.", self.accessed.trim()));
                }
            }
            SourceKind::Thesis => {
                o.i(&self.title);
                o.t(&format!(". {year}. "));
                o.t(&dot(&Self::some(&[&self.publisher, &self.thesis_type("PhD dissertation")]).join(", ")));
            }
            _ => {
                o.i(&self.title);
                o.t(". ");
                let ed = self.edition_text("ed.");
                if !ed.is_empty() {
                    o.t(&format!("{ed}, "));
                }
                o.t(&format!("{}.", self.place_year(&year)));
            }
        }
        let link = self.link();
        if self.kind != SourceKind::Web && !link.is_empty() {
            o.t(&format!(" {link}."));
        }
        o.done()
    }

    /// Chicago author-date (`author_date`) or notes and bibliography: "Doe,
    /// John Paul, and Ann Roe. 2020. *Title*. City: Publisher."
    fn chicago_entry(&self, author_date: bool) -> Vec<Piece> {
        let mut o = Out::default();
        let (people, eds) = self.creators();
        let names: Vec<String> = people.iter().enumerate().map(|(i, (l, f))| if f.is_empty() { l.clone() } else if i == 0 { format!("{l}, {f}") } else { format!("{f} {l}") }).collect();
        let mut names = if names.len() > 10 { format!("{}, et al", names[..7].join(", ")) } else { join(names, "and", true) };
        if eds && !names.is_empty() {
            names.push_str(if people.len() > 1 { ", eds" } else { ", ed" });
        }
        if !names.is_empty() {
            o.t(&format!("{} ", dot(&names)));
        }
        let year = self.year_or_nd();
        if author_date {
            o.t(&format!("{year}. "));
        }
        let place = self.place();
        let ed = self.edition_text("ed.");
        match self.kind {
            SourceKind::Article => {
                o.t(&format!("\u{201C}{}\u{201D} ", dot(&self.title)));
                o.i(&self.journal);
                o.t(format!(" {}", self.volume).trim_end());
                if !self.issue.is_empty() {
                    o.t(&if author_date { format!(" ({})", self.issue) } else { format!(", no. {}", self.issue) });
                }
                if !author_date {
                    o.t(&format!(" ({year})"));
                }
                if !self.pages.is_empty() {
                    o.t(&format!(": {}", self.pages));
                }
                o.t(".");
            }
            SourceKind::Chapter | SourceKind::Conference => {
                o.t(&format!("\u{201C}{}\u{201D} In ", dot(&self.title)));
                o.i(&self.book_title);
                if !eds && !self.editors.is_empty() {
                    o.t(&format!(", edited by {}", join(self.editor_people().iter().map(first_last).collect(), "and", false)));
                }
                for x in [&ed, &self.pages] {
                    if !x.is_empty() {
                        o.t(&format!(", {x}"));
                    }
                }
                o.t(". ");
                if author_date {
                    o.t(&dot(&place));
                } else {
                    o.t(&format!("{}.", self.place_year(&year)));
                }
            }
            SourceKind::Web => {
                o.t(&format!("\u{201C}{}\u{201D} ", dot(&self.title)));
                if !self.journal.is_empty() {
                    o.t(&format!("{}. ", self.journal));
                }
                if !author_date {
                    o.t(&format!("{year}. "));
                }
                if !self.accessed.trim().is_empty() {
                    o.t(&format!("Accessed {}. ", self.accessed.trim()));
                }
                if !self.url.is_empty() {
                    o.t(&format!("{}.", self.url));
                }
            }
            SourceKind::Thesis => {
                o.t(&format!("\u{201C}{}\u{201D} ", dot(&self.title)));
                let mut parts = Self::some(&[&self.thesis_type("PhD diss."), &self.publisher]);
                if !author_date {
                    parts.push(year);
                }
                o.t(&dot(&parts.join(", ")));
            }
            _ => {
                o.i(&self.title);
                o.t(". ");
                if !ed.is_empty() {
                    o.t(&format!("{} ", dot(&ed)));
                }
                if author_date {
                    o.t(&dot(&place));
                } else {
                    o.t(&format!("{}.", self.place_year(&year)));
                }
            }
        }
        let link = self.link();
        if self.kind != SourceKind::Web && !link.is_empty() {
            o.t(&format!(" {link}."));
        }
        o.done()
    }

    /// IEEE: "[1] J. P. Doe and A. Roe, *Title*. City: Publisher, 2020."
    fn ieee_entry(&self, number: usize) -> Vec<Piece> {
        let mut o = Out::default();
        o.t(&format!("[{number}] "));
        let (people, eds) = self.creators();
        let short = |p: &[(String, String)]| join(p.iter().map(|(l, f)| if f.is_empty() { l.clone() } else { format!("{} {l}", initials(f)) }).collect(), "and", false);
        let mut names = short(&people);
        if eds && !names.is_empty() {
            names.push_str(if people.len() > 1 { ", Eds." } else { ", Ed." });
        }
        if !names.is_empty() {
            o.t(&format!("{names}, "));
        }
        let year = self.year_or_nd();
        let edn = self.edition_text("ed.");
        match self.kind {
            SourceKind::Article => {
                o.t(&format!("\u{201C}{},\u{201D} ", self.title));
                o.i(&self.journal);
                if !self.volume.is_empty() {
                    o.t(&format!(", vol. {}", self.volume));
                }
                if !self.issue.is_empty() {
                    o.t(&format!(", no. {}", self.issue));
                }
                if !self.pages.is_empty() {
                    o.t(&format!(", pp. {}", self.pages));
                }
                o.t(&format!(", {year}."));
            }
            SourceKind::Chapter | SourceKind::Conference => {
                o.t(&format!("\u{201C}{},\u{201D} in ", self.title));
                o.i(&self.book_title);
                let ed = self.editor_people();
                if !eds && !ed.is_empty() {
                    o.t(&format!(", {}, {}", short(&ed), if ed.len() > 1 { "Eds." } else { "Ed." }));
                }
                if !edn.is_empty() {
                    o.t(&format!(", {edn}"));
                }
                if self.kind == SourceKind::Conference {
                    for x in Self::some(&[&self.city, &self.publisher]) {
                        o.t(&format!(", {x}"));
                    }
                    o.t(&format!(", {year}"));
                } else {
                    o.stop();
                    o.t(&self.place_year(&year));
                }
                if !self.pages.is_empty() {
                    o.t(&format!(", pp. {}", self.pages));
                }
                o.t(".");
            }
            SourceKind::Web => {
                o.t(&format!("\u{201C}{},\u{201D} {year}. ", self.title));
                if !self.url.is_empty() {
                    o.t(&format!("[Online]. Available: {}", self.url));
                }
                if !self.accessed.trim().is_empty() {
                    o.t(&format!(" (accessed {}).", self.accessed.trim()));
                }
            }
            SourceKind::Thesis => {
                o.t(&format!("\u{201C}{},\u{201D} {}.", self.title, Self::some(&[&self.thesis_type("Ph.D. dissertation"), &self.publisher, &self.city, &year]).join(", ")));
            }
            _ => {
                o.i(&self.title);
                if !edn.is_empty() {
                    o.t(&format!(", {edn}"));
                }
                if self.kind == SourceKind::Report && !self.issue.is_empty() {
                    o.t(&format!(", Rep. {}", self.issue));
                }
                o.stop();
                o.t(&format!("{}.", self.place_year(&year)));
            }
        }
        if self.kind != SourceKind::Web {
            let d = self.link();
            if !self.doi.trim().is_empty() {
                o.end_with(&format!(", doi: {}.", d.trim_start_matches("https://doi.org/")));
            } else if !d.is_empty() {
                o.t(&format!(" [Online]. Available: {d}"));
            }
        }
        o.done()
    }

    /// Vancouver (Citing Medicine): "1. Doe JP, Roe A. Title. City:
    /// Publisher; 2020." No italics; past six authors, "et al."
    fn vancouver_entry(&self, number: usize) -> Vec<Piece> {
        let initials = |f: &str| f.split(|c: char| c.is_whitespace() || c == '-' || c == '.').filter_map(|w| w.chars().next()).flat_map(char::to_uppercase).collect::<String>();
        let list = |p: &[(String, String)]| {
            let mut v: Vec<String> = p.iter().take(6).map(|(l, f)| if f.is_empty() { l.clone() } else { format!("{l} {}", initials(f)) }).collect();
            if p.len() > 6 {
                v.push("et al".into());
            }
            v.join(", ")
        };
        let (people, eds) = self.creators();
        let mut names = list(&people);
        if eds && !names.is_empty() {
            names.push_str(if people.len() > 1 { ", editors" } else { ", editor" });
        }
        let mut s = format!("{number}. ");
        if !names.is_empty() {
            s.push_str(&dot(&names));
            s.push(' ');
        }
        let year = self.year.trim();
        // " City: Publisher; 2020."
        let pub_year = |s: &mut String| {
            let place = self.place();
            match (place.as_str(), year) {
                ("", "") => {}
                (p, "") => s.push_str(&format!(" {p}.")),
                ("", y) => s.push_str(&format!(" {y}.")),
                (p, y) => s.push_str(&format!(" {p}; {y}.")),
            }
        };
        let edition = self.edition_text("ed.");
        match self.kind {
            SourceKind::Article => {
                s.push_str(&dot(&self.title));
                if !self.journal.is_empty() {
                    s.push_str(&format!(" {}", dot(&self.journal)));
                }
                if !year.is_empty() {
                    s.push_str(&format!(" {year}"));
                }
                if !self.volume.is_empty() {
                    s.push_str(&format!(";{}", self.volume));
                }
                if !self.issue.is_empty() {
                    s.push_str(&format!("({})", self.issue));
                }
                if !self.pages.is_empty() {
                    s.push_str(&format!(":{}", self.pages));
                }
                s = dot(s.trim_end());
            }
            SourceKind::Chapter | SourceKind::Conference => {
                s.push_str(&dot(&self.title));
                s.push_str(" In:");
                let ed = self.editor_people();
                if !eds && !ed.is_empty() {
                    s.push_str(&format!(" {}, {}.", list(&ed), if ed.len() > 1 { "editors" } else { "editor" }));
                }
                if !self.book_title.is_empty() {
                    s.push_str(&format!(" {}", dot(&self.book_title)));
                }
                if !edition.is_empty() {
                    s.push_str(&format!(" {}", dot(&edition)));
                }
                pub_year(&mut s);
                if !self.pages.is_empty() {
                    s.push_str(&format!(" p. {}.", self.pages));
                }
            }
            SourceKind::Web => {
                s.push_str(&format!("{} [Internet].", self.title.trim_end_matches('.')));
                let cited = if self.accessed.trim().is_empty() { String::new() } else { format!(" [cited {}]", self.accessed.trim()) };
                let site = match (self.journal.trim(), year) {
                    ("", "") if cited.is_empty() => String::new(),
                    ("", "") => format!("{cited}."),
                    (j, "") => format!(" {j}{cited}."),
                    ("", y) => format!(" {y}{cited}."),
                    (j, y) => format!(" {j}; {y}{cited}."),
                };
                s.push_str(&site);
                if !self.url.is_empty() {
                    s.push_str(&format!(" Available from: {}", self.url));
                }
            }
            SourceKind::Thesis => {
                s.push_str(&format!("{} [{}].", self.title.trim_end_matches('.'), self.thesis_type("dissertation")));
                pub_year(&mut s);
            }
            _ => {
                s.push_str(&dot(&self.title));
                if !edition.is_empty() {
                    s.push_str(&format!(" {}", dot(&edition)));
                }
                pub_year(&mut s);
            }
        }
        if self.kind != SourceKind::Web {
            if !self.doi.trim().is_empty() {
                s.push_str(&format!(" doi:{}", self.link().trim_start_matches("https://doi.org/")));
            } else if !self.url.trim().is_empty() {
                s.push_str(&format!(" Available from: {}", self.url.trim()));
            }
        }
        vec![(s, false)]
    }

    /// Harvard (Cite Them Right): "Doe, J.P. and Roe, A. (2020) *Title*.
    /// City: Publisher." Past three authors, "et al."
    fn harvard_entry(&self) -> Vec<Piece> {
        let mut o = Out::default();
        let initials = |f: &str| f.split(|c: char| c.is_whitespace() || c == '-' || c == '.').filter_map(|w| w.chars().next()).map(|c| format!("{}.", c.to_uppercase())).collect::<String>();
        let name = |(l, f): &(String, String)| if f.is_empty() { l.clone() } else { format!("{l}, {}", initials(f)) };
        let list = |p: &[(String, String)]| if p.len() > 3 { format!("{} et al.", name(&p[0])) } else { join_plain(p.iter().map(name).collect(), "and") };
        let (people, eds) = self.creators();
        let mut names = list(&people);
        if eds && !names.is_empty() {
            names.push_str(if people.len() > 1 { " (eds)" } else { " (ed.)" });
        }
        let year = format!("({})", self.year_or("no date"));
        let title = self.title.trim_end_matches('.');
        let plain_title = self.kind == SourceKind::Article || self.kind.in_book();
        if names.is_empty() {
            // The title takes the place of the authors.
            o.push(title, !plain_title);
            o.t(&format!(" {year}"));
        } else {
            o.t(&format!("{names} {year} "));
        }
        let pages = if self.pages.contains(['-', '\u{2013}']) { format!("pp. {}", self.pages) } else { format!("p. {}", self.pages) };
        let place = self.place();
        let edition = self.edition_text("edn");
        match self.kind {
            SourceKind::Article => {
                if !names.is_empty() {
                    o.t(&format!("\u{2018}{title}\u{2019}"));
                }
                if !self.journal.is_empty() {
                    o.t(", ");
                    o.i(&self.journal);
                }
                let vol = format!("{}{}", self.volume, if self.issue.is_empty() { String::new() } else { format!("({})", self.issue) });
                if !vol.is_empty() {
                    o.t(&format!(", {vol}"));
                }
                if !self.pages.is_empty() {
                    o.t(&format!(", {pages}"));
                }
                o.t(".");
            }
            SourceKind::Chapter | SourceKind::Conference => {
                if !names.is_empty() {
                    o.t(&format!("\u{2018}{title}\u{2019}"));
                }
                o.t(", in ");
                let ed = self.editor_people();
                if !eds && !ed.is_empty() {
                    o.t(&format!("{} ({}) ", list(&ed), if ed.len() > 1 { "eds" } else { "ed." }));
                }
                o.i(&self.book_title);
                o.t(". ");
                if !edition.is_empty() {
                    o.t(&format!("{} ", dot(&edition)));
                }
                o.t(&place);
                if !self.pages.is_empty() {
                    o.t(&format!(", {pages}"));
                }
                o.t(".");
            }
            SourceKind::Web => {
                if !names.is_empty() {
                    o.i(title);
                }
                o.t(". ");
                if !self.url.is_empty() {
                    o.t(&format!("Available at: {}", self.url));
                    if !self.accessed.trim().is_empty() {
                        o.t(&format!(" (Accessed: {})", self.accessed.trim()));
                    }
                    o.t(".");
                }
            }
            SourceKind::Thesis => {
                if !names.is_empty() {
                    o.i(title);
                }
                o.t(". ");
                o.t(&dot(&Self::some(&[&self.thesis_type("PhD thesis"), &self.publisher]).join(". ")));
            }
            _ => {
                if !names.is_empty() {
                    o.i(title);
                }
                o.t(". ");
                if !edition.is_empty() {
                    o.t(&format!("{} ", dot(&edition)));
                }
                if !place.is_empty() {
                    o.t(&dot(&place));
                }
            }
        }
        let link = self.link();
        if self.kind != SourceKind::Web && !link.is_empty() {
            o.t(&format!(" Available at: {link}."));
        }
        o.done()
    }
}

impl Document {
    /// The number of each cited source (by lower case tag), in the order of
    /// first citation.
    pub fn cite_numbers(&self) -> HashMap<String, usize> {
        let mut out = HashMap::new();
        for (_, f) in self.fields() {
            if let FieldKind::Citation(tag) = &f.kind {
                let n = out.len() + 1;
                out.entry(tag.to_lowercase()).or_insert(n);
            }
        }
        out
    }

    /// Sources in bibliography order: cited ones by number (numbered
    /// styles), all by author and title otherwise.
    pub fn bibliography_order(&self) -> Vec<(&Source, usize)> {
        let nums = self.cite_numbers();
        let b = &self.biblio;
        let mut v: Vec<(&Source, usize)> = b.sources.iter().map(|s| (s, nums.get(&s.tag.to_lowercase()).copied().unwrap_or(0))).collect();
        if b.style.numbered() {
            v.retain(|x| x.1 > 0);
            v.sort_by_key(|x| x.1);
        } else {
            let key = |s: &Source| crate::fold(&format!("{} {} {}", s.authors, s.title, s.year));
            v.sort_by_key(|x| key(x.0));
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book() -> Source {
        Source { tag: "Doe20".into(), kind: SourceKind::Book, authors: "Doe, John Paul; Roe, Ann".into(), title: "Rust Things".into(), year: "2020".into(), city: "Madrid".into(), publisher: "Pub".into(), ..Default::default() }
    }

    fn text(p: &[Piece]) -> String {
        p.iter().map(|(t, it)| if *it { format!("*{t}*") } else { t.clone() }).collect()
    }

    #[test]
    fn formats() {
        let b = book();
        assert_eq!(b.citation(CiteStyle::Apa, 1), "(Doe & Roe, 2020)");
        assert_eq!(b.citation(CiteStyle::Mla, 1), "(Doe and Roe)");
        assert_eq!(b.citation(CiteStyle::Ieee, 3), "[3]");
        assert_eq!(text(&b.entry(CiteStyle::Apa, 1)), "Doe, J. P., & Roe, A. (2020). *Rust Things*. Madrid: Pub.");
        assert_eq!(text(&b.entry(CiteStyle::Mla, 1)), "Doe, John Paul, and Ann Roe. *Rust Things*. Madrid: Pub, 2020.");
        assert_eq!(text(&b.entry(CiteStyle::Ieee, 2)), "[2] J. P. Doe and A. Roe, *Rust Things*. Madrid: Pub, 2020.");
        let a = Source { kind: SourceKind::Article, authors: "Smith, Al".into(), title: "On X".into(), year: "1999".into(), journal: "J. Stuff".into(), volume: "4".into(), pages: "1-9".into(), ..Default::default() };
        assert_eq!(text(&a.entry(CiteStyle::Apa, 1)), "Smith, A. (1999). On X. *J. Stuff*, *4*, 1-9.");
        let mut bib = Bibliography { sources: vec![b.clone()], style: CiteStyle::Apa };
        assert_eq!(bib.new_tag(&b), "Doe20a");
        bib.sources.clear();
        assert_eq!(bib.new_tag(&b), "Doe20");
    }

    #[test]
    fn chicago() {
        let b = book();
        assert_eq!(b.citation(CiteStyle::ChicagoAuthorDate, 1), "(Doe and Roe 2020)");
        assert_eq!(text(&b.entry(CiteStyle::ChicagoAuthorDate, 1)), "Doe, John Paul, and Ann Roe. 2020. *Rust Things*. Madrid: Pub.");
        assert_eq!(text(&b.entry(CiteStyle::ChicagoNotes, 1)), "Doe, John Paul, and Ann Roe. *Rust Things*. Madrid: Pub, 2020.");
        assert_eq!(text(&b.note_form()), "John Paul Doe and Ann Roe, *Rust Things* (Madrid: Pub, 2020).");
        assert_eq!(b.citation(CiteStyle::ChicagoNotes, 1), "John Paul Doe and Ann Roe, Rust Things (Madrid: Pub, 2020).");
        let a = Source { kind: SourceKind::Article, authors: "Smith, Al".into(), title: "On X".into(), year: "1999".into(), journal: "J. Stuff".into(), volume: "4".into(), pages: "1-9".into(), ..Default::default() };
        assert_eq!(text(&a.entry(CiteStyle::ChicagoAuthorDate, 1)), "Smith, Al. 1999. \u{201C}On X.\u{201D} *J. Stuff* 4: 1-9.");
        assert_eq!(text(&a.entry(CiteStyle::ChicagoNotes, 1)), "Smith, Al. \u{201C}On X.\u{201D} *J. Stuff* 4 (1999): 1-9.");
    }

    /// Each kind of source in each style: the entry and the citation,
    /// then the note form.
    #[test]
    fn every_kind_in_every_style() {
        let want = [
            r#"Doe, J. (2020). A Chapter. In E. Ed & A. Roe (Eds.), *The Book* (2nd ed., pp. 10-20). Madrid: Pub.   ||| (Doe, 2020)"#,
            r#"Doe, John. “A Chapter.” *The Book*, edited by Eve Ed and Al Roe, 2nd ed., Madrid: Pub, 2020, pp. 10-20.   ||| (Doe)"#,
            r#"[1] J. Doe, “A Chapter,” in *The Book*, E. Ed and A. Roe, Eds., 2nd ed. Madrid: Pub, 2020, pp. 10-20.   ||| [1]"#,
            r#"Doe, John. 2020. “A Chapter.” In *The Book*, edited by Eve Ed and Al Roe, 2nd ed., 10-20. Madrid: Pub.   ||| (Doe 2020)"#,
            r#"Doe, John. “A Chapter.” In *The Book*, edited by Eve Ed and Al Roe, 2nd ed., 10-20. Madrid: Pub, 2020.   ||| John Doe, “A Chapter,” in The Book, ed. Eve Ed and Al Roe (Madrid: Pub, 2020), 10-20."#,
            r#"1. Doe J. A Chapter. In: Ed E, Roe A, editors. The Book. 2nd ed. Madrid: Pub; 2020. p. 10-20.   ||| (1)"#,
            r#"Doe, J. (2020) ‘A Chapter’, in Ed, E. and Roe, A. (eds) *The Book*. 2nd edn. Madrid: Pub, pp. 10-20.   ||| (Doe, 2020)"#,
            r#"John Doe, “A Chapter,” in *The Book*, ed. Eve Ed and Al Roe (Madrid: Pub, 2020), 10-20."#,
            r#"Doe, J. (2021). A Paper. In *Proc. of Things* (pp. 1-4). Rome: IEEE. https://doi.org/10.1/xy   ||| (Doe, 2021)"#,
            r#"Doe, John. “A Paper.” *Proc. of Things*, Rome: IEEE, 2021, pp. 1-4. https://doi.org/10.1/xy.   ||| (Doe)"#,
            r#"[1] J. Doe, “A Paper,” in *Proc. of Things*, Rome, IEEE, 2021, pp. 1-4, doi: 10.1/xy.   ||| [1]"#,
            r#"Doe, John. 2021. “A Paper.” In *Proc. of Things*, 1-4. Rome: IEEE. https://doi.org/10.1/xy.   ||| (Doe 2021)"#,
            r#"Doe, John. “A Paper.” In *Proc. of Things*, 1-4. Rome: IEEE, 2021. https://doi.org/10.1/xy.   ||| John Doe, “A Paper,” in Proc. of Things (Rome: IEEE, 2021), 1-4."#,
            r#"1. Doe J. A Paper. In: Proc. of Things. Rome: IEEE; 2021. p. 1-4. doi:10.1/xy   ||| (1)"#,
            r#"Doe, J. (2021) ‘A Paper’, in *Proc. of Things*. Rome: IEEE, pp. 1-4. Available at: https://doi.org/10.1/xy.   ||| (Doe, 2021)"#,
            r#"John Doe, “A Paper,” in *Proc. of Things* (Rome: IEEE, 2021), 1-4."#,
            r#"Doe, J. (2019). *My Thesis* [Master's thesis, Univ. of X].   ||| (Doe, 2019)"#,
            r#"Doe, John. *My Thesis*. 2019. Univ. of X, Master's thesis.   ||| (Doe)"#,
            r#"[1] J. Doe, “My Thesis,” Master's thesis, Univ. of X, Oslo, 2019.   ||| [1]"#,
            r#"Doe, John. 2019. “My Thesis.” Master's thesis, Univ. of X.   ||| (Doe 2019)"#,
            r#"Doe, John. “My Thesis.” Master's thesis, Univ. of X, 2019.   ||| John Doe, “My Thesis” (Master's thesis, Univ. of X, 2019)."#,
            r#"1. Doe J. My Thesis [Master's thesis]. Oslo: Univ. of X; 2019.   ||| (1)"#,
            r#"Doe, J. (2019) *My Thesis*. Master's thesis. Univ. of X.   ||| (Doe, 2019)"#,
            r#"John Doe, “My Thesis” (Master's thesis, Univ. of X, 2019)."#,
            r#"Smith, A. (1999). On X. *J. Stuff*, *4*(2), 1-9. https://doi.org/10.1/abc   ||| (Smith, 1999)"#,
            r#"Smith, Al. “On X.” *J. Stuff* 4.2 (1999): 1-9. https://doi.org/10.1/abc.   ||| (Smith)"#,
            r#"[1] A. Smith, “On X,” *J. Stuff*, vol. 4, no. 2, pp. 1-9, 1999, doi: 10.1/abc.   ||| [1]"#,
            r#"Smith, Al. 1999. “On X.” *J. Stuff* 4 (2): 1-9. https://doi.org/10.1/abc.   ||| (Smith 1999)"#,
            r#"Smith, Al. “On X.” *J. Stuff* 4, no. 2 (1999): 1-9. https://doi.org/10.1/abc.   ||| Al Smith, “On X,” J. Stuff 4, no. 2 (1999): 1-9."#,
            r#"1. Smith A. On X. J. Stuff. 1999;4(2):1-9. doi:10.1/abc   ||| (1)"#,
            r#"Smith, A. (1999) ‘On X’, *J. Stuff*, 4(2), pp. 1-9. Available at: https://doi.org/10.1/abc.   ||| (Smith, 1999)"#,
            r#"Al Smith, “On X,” *J. Stuff* 4, no. 2 (1999): 1-9."#,
            r#"Ed, E. (Ed.). (2001). *Edited Book* (3rd ed.). Paris: Pub.   ||| (Ed, 2001)"#,
            r#"Ed, Eve, editor. *Edited Book*. 3rd ed., Paris: Pub, 2001.   ||| (Ed)"#,
            r#"[1] E. Ed, Ed., *Edited Book*, 3rd ed. Paris: Pub, 2001.   ||| [1]"#,
            r#"Ed, Eve, ed. 2001. *Edited Book*. 3rd ed. Paris: Pub.   ||| (Ed 2001)"#,
            r#"Ed, Eve, ed. *Edited Book*. 3rd ed. Paris: Pub, 2001.   ||| Eve Ed, ed., Edited Book, 3rd ed. (Paris: Pub, 2001)."#,
            r#"1. Ed E, editor. Edited Book. 3rd ed. Paris: Pub; 2001.   ||| (1)"#,
            r#"Ed, E. (ed.) (2001) *Edited Book*. 3rd edn. Paris: Pub.   ||| (Ed, 2001)"#,
            r#"Eve Ed, ed., *Edited Book*, 3rd ed. (Paris: Pub, 2001)."#,
            r#"Acme. (2024). *Page*. Retrieved 2024-05-01, from https://x.test   ||| (Acme, 2024)"#,
            r#"Acme. *Page*. Acme site, 2024. <https://x.test>. Accessed 2024-05-01.   ||| (Acme)"#,
            r#"[1] Acme, “Page,” 2024. [Online]. Available: https://x.test (accessed 2024-05-01).   ||| [1]"#,
            r#"Acme. 2024. “Page.” Acme site. Accessed 2024-05-01. https://x.test.   ||| (Acme 2024)"#,
            r#"Acme. “Page.” Acme site. 2024. Accessed 2024-05-01. https://x.test.   ||| Acme, “Page,” Acme site, 2024, https://x.test."#,
            r#"1. Acme. Page [Internet]. Acme site; 2024 [cited 2024-05-01]. Available from: https://x.test   ||| (1)"#,
            r#"Acme (2024) *Page*. Available at: https://x.test (Accessed: 2024-05-01).   ||| (Acme, 2024)"#,
            r#"Acme, “Page,” Acme site, 2024, https://x.test."#,
            r#"Doe, J. (2018). *Annual Report* (Report No. TR-7). MIT.   ||| (Doe, 2018)"#,
            r#"Doe, John. *Annual Report*. MIT, 2018.   ||| (Doe)"#,
            r#"[1] J. Doe, *Annual Report*, Rep. TR-7. MIT, 2018.   ||| [1]"#,
            r#"Doe, John. 2018. *Annual Report*. MIT.   ||| (Doe 2018)"#,
            r#"Doe, John. *Annual Report*. MIT, 2018.   ||| John Doe, Annual Report (MIT, 2018)."#,
            r#"1. Doe J. Annual Report. MIT; 2018.   ||| (1)"#,
            r#"Doe, J. (2018) *Annual Report*. MIT.   ||| (Doe, 2018)"#,
            r#"John Doe, *Annual Report* (MIT, 2018)."#,
        ];
        let mut got = Vec::new();
        for s in samples() {
            for st in CiteStyle::ALL {
                got.push(format!("{}   ||| {}", text(&s.entry(st, 1)), s.citation(st, 1)));
            }
            got.push(text(&s.note_form()));
        }
        for (g, w) in got.iter().zip(want) {
            assert_eq!(g, w);
        }
        assert_eq!(got.len(), want.len());
    }

    #[test]
    fn editions_and_links() {
        let mut s = Source { title: "T".into(), ..Default::default() };
        for (e, want) in [("1", ""), ("2", "2nd ed."), ("3", "3rd ed."), ("11", "11th ed."), ("22", "22nd ed."), ("Rev. ed.", "Rev. ed.")] {
            s.edition = e.into();
            assert_eq!(s.edition_text("ed."), want);
        }
        s.url = "https://x.test".into();
        assert_eq!(s.link(), "https://x.test");
        for d in ["10.1/a", "doi:10.1/a", "https://doi.org/10.1/a"] {
            s.doi = d.into();
            assert_eq!(s.link(), "https://doi.org/10.1/a");
        }
        assert_eq!(SourceKind::ALL.map(|k| SourceKind::from_key(k.key())), SourceKind::ALL);
        // Editors name the citation when there are no authors.
        let e = Source { editors: "Ed, Eve; Roe, Al".into(), title: "T".into(), year: "2001".into(), ..Default::default() };
        assert_eq!(e.citation(CiteStyle::Apa, 1), "(Ed & Roe, 2001)");
        assert_eq!(Bibliography::default().new_tag(&e), "Ed01");
    }

    fn samples() -> Vec<Source> {
        vec![
            Source { kind: SourceKind::Chapter, authors: "Doe, John".into(), title: "A Chapter".into(), book_title: "The Book".into(), editors: "Ed, Eve; Roe, Al".into(), edition: "2".into(), pages: "10-20".into(), year: "2020".into(), city: "Madrid".into(), publisher: "Pub".into(), ..Default::default() },
            Source { kind: SourceKind::Conference, authors: "Doe, John".into(), title: "A Paper".into(), book_title: "Proc. of Things".into(), pages: "1-4".into(), year: "2021".into(), city: "Rome".into(), publisher: "IEEE".into(), doi: "10.1/xy".into(), ..Default::default() },
            Source { kind: SourceKind::Thesis, authors: "Doe, John".into(), title: "My Thesis".into(), journal: "Master's thesis".into(), publisher: "Univ. of X".into(), city: "Oslo".into(), year: "2019".into(), ..Default::default() },
            Source { kind: SourceKind::Article, authors: "Smith, Al".into(), title: "On X".into(), year: "1999".into(), journal: "J. Stuff".into(), volume: "4".into(), issue: "2".into(), pages: "1-9".into(), doi: "10.1/abc".into(), ..Default::default() },
            Source { kind: SourceKind::Book, editors: "Ed, Eve".into(), title: "Edited Book".into(), edition: "3".into(), year: "2001".into(), city: "Paris".into(), publisher: "Pub".into(), ..Default::default() },
            Source { kind: SourceKind::Web, authors: "Acme".into(), title: "Page".into(), journal: "Acme site".into(), year: "2024".into(), url: "https://x.test".into(), accessed: "2024-05-01".into(), ..Default::default() },
            Source { kind: SourceKind::Report, authors: "Doe, John".into(), title: "Annual Report".into(), issue: "TR-7".into(), year: "2018".into(), publisher: "MIT".into(), ..Default::default() },
        ]
    }

    #[test]
    fn vancouver() {
        let b = book();
        assert!(CiteStyle::Vancouver.numbered());
        assert_eq!(b.citation(CiteStyle::Vancouver, 2), "(2)");
        assert_eq!(text(&b.entry(CiteStyle::Vancouver, 1)), "1. Doe JP, Roe A. Rust Things. Madrid: Pub; 2020.");
        let a = Source { kind: SourceKind::Article, authors: "Smith, Al; Jones, Jean-Luc".into(), title: "On X".into(), year: "1999".into(), journal: "J Stuff".into(), volume: "4".into(), pages: "1-9".into(), ..Default::default() };
        assert_eq!(text(&a.entry(CiteStyle::Vancouver, 3)), "3. Smith A, Jones JL. On X. J Stuff. 1999;4:1-9.");
        let w = Source { kind: SourceKind::Web, authors: "World Health Organization".into(), title: "Malaria".into(), year: "2024".into(), journal: "WHO".into(), url: "https://who.int/m".into(), ..Default::default() };
        assert_eq!(text(&w.entry(CiteStyle::Vancouver, 1)), "1. World Health Organization. Malaria [Internet]. WHO; 2024. Available from: https://who.int/m");
        let many = Source { authors: "A, a; B, b; C, c; D, d; E, e; F, f; G, g".into(), title: "T".into(), ..Default::default() };
        assert_eq!(text(&many.entry(CiteStyle::Vancouver, 1)), "1. A A, B B, C C, D D, E E, F F, et al. T.");
    }

    #[test]
    fn harvard() {
        let b = book();
        assert!(!CiteStyle::Harvard.numbered());
        assert_eq!(b.citation(CiteStyle::Harvard, 1), "(Doe and Roe, 2020)");
        assert_eq!(text(&b.entry(CiteStyle::Harvard, 1)), "Doe, J.P. and Roe, A. (2020) *Rust Things*. Madrid: Pub.");
        let a = Source { kind: SourceKind::Article, authors: "Smith, Al".into(), title: "On X".into(), year: "1999".into(), journal: "J. Stuff".into(), volume: "4".into(), pages: "1-9".into(), ..Default::default() };
        assert_eq!(text(&a.entry(CiteStyle::Harvard, 1)), "Smith, A. (1999) \u{2018}On X\u{2019}, *J. Stuff*, 4, pp. 1-9.");
        let w = Source { kind: SourceKind::Web, authors: "Acme".into(), title: "Site".into(), url: "https://x.test".into(), ..Default::default() };
        assert_eq!(w.citation(CiteStyle::Harvard, 1), "(Acme, no date)");
        assert_eq!(text(&w.entry(CiteStyle::Harvard, 1)), "Acme (no date) *Site*. Available at: https://x.test.");
        let four = Source { authors: "A, Ann; B, Bo; C, Cy; D, Di".into(), title: "T".into(), year: "2001".into(), ..Default::default() };
        assert_eq!(four.citation(CiteStyle::Harvard, 1), "(A et al., 2001)");
        assert_eq!(text(&four.entry(CiteStyle::Harvard, 1)), "A, A. et al. (2001) *T*.");
        let three = Source { authors: "A, Ann; B, Bo; C, Cy".into(), title: "T".into(), year: "2001".into(), ..Default::default() };
        assert_eq!(three.citation(CiteStyle::Harvard, 1), "(A, B and C, 2001)");
        assert_eq!(text(&three.entry(CiteStyle::Harvard, 1)), "A, A., B, B. and C, C. (2001) *T*.");
        let anon = Source { title: "Anonymous Book".into(), year: "1850".into(), city: "London".into(), publisher: "Pub".into(), ..Default::default() };
        assert_eq!(anon.citation(CiteStyle::Harvard, 1), "(Anonymous Book, 1850)");
        assert_eq!(text(&anon.entry(CiteStyle::Harvard, 1)), "*Anonymous Book* (1850). London: Pub.");
    }
}
