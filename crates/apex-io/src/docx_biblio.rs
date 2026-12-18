//! Bibliography sources in .docx files: a custom XML part
//! (`customXml/itemN.xml`) holding `b:Sources`, as Word keeps them.

use std::fmt::Write as _;

use apex_doc::{Bibliography, CiteStyle, Source, SourceKind};

use crate::xml::{Ev, HEADER, Reader, esc, local};
use crate::zip::{ZipReader, ZipWriter};

pub(crate) const NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/bibliography";
pub(crate) const REL: &str = r#"<Relationship Id="rIdB" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml" Target="../customXml/item1.xml"/>"#;
pub(crate) const CONTENT_TYPE: &str = r#"<Override PartName="/customXml/itemProps1.xml" ContentType="application/vnd.openxmlformats-officedocument.customXmlProperties+xml"/>"#;

fn kind_of(v: &str) -> SourceKind {
    match v {
        "Book" => SourceKind::Book,
        "BookSection" => SourceKind::Chapter,
        "JournalArticle" | "ArticleInAPeriodical" => SourceKind::Article,
        "ConferenceProceedings" => SourceKind::Conference,
        "InternetSite" | "DocumentFromInternetSite" => SourceKind::Web,
        "Report" => SourceKind::Report,
        _ => SourceKind::Other,
    }
}

/// Word has no thesis: a report whose type says so.
fn kind_name(k: SourceKind) -> &'static str {
    match k {
        SourceKind::Book => "Book",
        SourceKind::Chapter => "BookSection",
        SourceKind::Article => "JournalArticle",
        SourceKind::Conference => "ConferenceProceedings",
        SourceKind::Web => "InternetSite",
        SourceKind::Report | SourceKind::Thesis => "Report",
        SourceKind::Other => "Misc",
    }
}

/// A report's type that makes it a thesis ("PhD thesis", "Tesis doctoral").
fn is_thesis_type(t: &str) -> bool {
    let t = t.to_lowercase();
    ["thesis", "dissertation", "tesis", "thèse", "these", "tesi", "dissertação", "dissertação", "doktorarbeit", "masterarbeit", "diplomarbeit"].iter().any(|w| t.contains(w))
}

/// Word's accessed date (year, month, day) as one text: "2024-05-01" when
/// all are numbers, else "May 1, 2024".
fn accessed_of(y: &str, m: &str, d: &str) -> String {
    let (y, m, d) = (y.trim(), m.trim(), d.trim());
    if let (Ok(_), Ok(mn), Ok(dn)) = (y.parse::<u32>(), m.parse::<u32>(), d.parse::<u32>()) {
        return format!("{y}-{mn:02}-{dn:02}");
    }
    let md = [m, d].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ");
    [md.as_str(), y].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ")
}

/// The other way: "2024-05-01" or "May 1, 2024" in Word's three parts;
/// other text as the year, as written.
fn accessed_parts(a: &str) -> (String, String, String) {
    let a = a.trim();
    let iso: Vec<&str> = a.split('-').collect();
    if iso.len() == 3 && iso.iter().all(|x| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit())) && iso[0].len() == 4 {
        return (iso[0].into(), iso[1].into(), iso[2].into());
    }
    if let Some((md, y)) = a.rsplit_once(',')
        && let Some((m, d)) = md.trim().rsplit_once(' ')
        && y.trim().len() == 4
    {
        return (y.trim().into(), m.trim().into(), d.trim().into());
    }
    (a.into(), String::new(), String::new())
}

/// The sources of the file, if it has any.
pub(crate) fn read(z: &ZipReader) -> Bibliography {
    let mut b = Bibliography::default();
    let names: Vec<String> = z.names().filter(|n| n.starts_with("customXml/item") && !n.contains("Props") && n.ends_with(".xml")).map(String::from).collect();
    for n in names {
        let Ok(xml) = z.read_string(&n) else { continue };
        if !xml.contains(NS) {
            continue;
        }
        parse(&xml, &mut b);
    }
    b
}

fn parse(xml: &str, b: &mut Bibliography) {
    let mut r = Reader::new(xml);
    let mut stack: Vec<String> = Vec::new();
    let mut cur: Option<Source> = None;
    let mut person: Option<(String, String)> = None;
    // Parts of the source that end up elsewhere (see "Source" below).
    let mut accessed: [String; 3] = Default::default();
    let mut thesis = String::new();
    let mut institution = String::new();
    loop {
        match r.next() {
            Ev::Eof => break,
            Ev::Start(t) => {
                let name = t.local();
                match name {
                    "Sources" => {
                        let s = t.attr("StyleName").map(|v| v.to_uppercase()).unwrap_or_default();
                        let sel = t.attr("SelectedStyle").map(|v| v.to_uppercase()).unwrap_or_default();
                        b.style = if s.contains("VANCOUVER") {
                            CiteStyle::Vancouver
                        } else if s.contains("HARVARD") || sel.contains("HARVARD") {
                            CiteStyle::Harvard
                        } else if s.contains("IEEE") || sel.contains("IEEE") {
                            CiteStyle::Ieee
                        } else if (s.contains("CHICAGO") || sel.contains("CHICAGO")) && s.contains("NOTE") {
                            CiteStyle::ChicagoNotes
                        } else if s.contains("CHICAGO") || sel.contains("CHICAGO") {
                            CiteStyle::ChicagoAuthorDate
                        } else if s.contains("MLA") || sel.contains("MLA") {
                            CiteStyle::Mla
                        } else {
                            CiteStyle::Apa
                        };
                    }
                    "Source" => cur = Some(Source::default()),
                    "Person" => person = Some(Default::default()),
                    _ => {}
                }
                let leaf = matches!(
                    name,
                    "Tag" | "SourceType" | "Title" | "Year" | "City" | "Publisher" | "JournalName" | "PeriodicalTitle" | "InternetSiteTitle" | "Volume" | "Pages" | "URL" | "Last" | "First" | "Middle" | "Corporate" | "Edition" | "Issue" | "BookTitle" | "ConferenceName" | "DOI" | "YearAccessed" | "MonthAccessed" | "DayAccessed" | "ThesisType" | "Institution" | "StandardNumber"
                );
                if !leaf {
                    stack.push(name.to_string());
                    continue;
                }
                // The authors and the editors (not translators…).
                let role = role_of(&stack);
                let v = r.text();
                let Some(s) = cur.as_mut() else { continue };
                match name {
                    "Tag" if stack.last().is_some_and(|x| x == "Source") => s.tag = v,
                    "SourceType" => s.kind = kind_of(v.trim()),
                    "Title" if stack.last().is_some_and(|x| x == "Source") => s.title = v,
                    "Year" => s.year = v,
                    "City" => s.city = v,
                    "Publisher" => s.publisher = v,
                    "JournalName" | "PeriodicalTitle" | "InternetSiteTitle" => s.journal = v,
                    "Volume" => s.volume = v,
                    "Pages" => s.pages = v,
                    "URL" => s.url = v,
                    "Edition" => s.edition = v,
                    "Issue" => s.issue = v,
                    "StandardNumber" if s.issue.is_empty() => s.issue = v,
                    "BookTitle" | "ConferenceName" => {
                        if s.book_title.is_empty() {
                            s.book_title = v;
                        }
                    }
                    "DOI" => s.doi = v,
                    "YearAccessed" => accessed[0] = v,
                    "MonthAccessed" => accessed[1] = v,
                    "DayAccessed" => accessed[2] = v,
                    "ThesisType" => thesis = v,
                    "Institution" => institution = v,
                    "Last" if role.is_some() => {
                        if let Some(p) = person.as_mut() {
                            p.0 = v;
                        }
                    }
                    "First" | "Middle" if role.is_some() => {
                        if let Some(p) = person.as_mut() {
                            if !p.1.is_empty() {
                                p.1.push(' ');
                            }
                            p.1.push_str(&v);
                        }
                    }
                    "Corporate" if role == Some(false) => add_name(&mut s.authors, &v, ""),
                    "Corporate" if role == Some(true) => add_name(&mut s.editors, &v, ""),
                    _ => {}
                }
            }
            Ev::End(n) => {
                let n = local(n);
                stack.pop();
                match n {
                    "Person" => {
                        if let (Some((l, f)), Some(s)) = (person.take(), cur.as_mut()) {
                            match role_of(&stack) {
                                Some(false) => add_name(&mut s.authors, &l, &f),
                                Some(true) => add_name(&mut s.editors, &l, &f),
                                None => {}
                            }
                        }
                    }
                    "Source" => {
                        if let Some(mut s) = cur.take() {
                            s.accessed = accessed_of(&accessed[0], &accessed[1], &accessed[2]);
                            if s.kind == SourceKind::Report && is_thesis_type(&thesis) {
                                s.kind = SourceKind::Thesis;
                                s.journal = std::mem::take(&mut thesis);
                            }
                            if s.publisher.is_empty() {
                                s.publisher = std::mem::take(&mut institution);
                            }
                            if !s.tag.is_empty() && b.source(&s.tag).is_none() {
                                b.sources.push(s);
                            }
                        }
                        accessed = Default::default();
                        thesis.clear();
                        institution.clear();
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

/// Whose names the open elements are, under a source's `b:Author`: the
/// authors (false), the editors (true) or others (None).
fn role_of(stack: &[String]) -> Option<bool> {
    let i = stack.iter().rposition(|x| x == "Source")?;
    if stack.get(i + 1).is_none_or(|x| x != "Author") {
        return None;
    }
    match stack.get(i + 2).map(String::as_str) {
        Some("Author") => Some(false),
        Some("Editor") => Some(true),
        _ => None,
    }
}

fn add_name(to: &mut String, last: &str, first: &str) {
    if last.trim().is_empty() {
        return;
    }
    if !to.is_empty() {
        to.push_str("; ");
    }
    to.push_str(last.trim());
    if !first.trim().is_empty() {
        let _ = write!(to, ", {}", first.trim());
    }
}

/// Whether `write` writes a part for `b`.
pub(crate) fn written(b: &Bibliography) -> bool {
    !b.sources.is_empty() || b.style != CiteStyle::default()
}

/// Writes the sources part (with its properties) when there are sources
/// or a style other than the default: Word keeps the chosen style there
/// even with no sources.
pub(crate) fn write(z: &mut ZipWriter, b: &Bibliography) -> bool {
    if !written(b) {
        return false;
    }
    let (name, xsl) = match b.style {
        CiteStyle::Apa => ("APA", "\\APASixthEditionOfficeOnline.xsl"),
        CiteStyle::Mla => ("MLA", "\\MLASeventhEditionOfficeOnline.xsl"),
        CiteStyle::Ieee => ("IEEE", "\\IEEE2006OfficeOnline.xsl"),
        // Word's Chicago style; the variant is kept in the style name.
        CiteStyle::ChicagoAuthorDate => ("Chicago", "\\ChicagoSixteenthEditionOfficeOnline.xsl"),
        CiteStyle::ChicagoNotes => ("Chicago Notes", "\\ChicagoSixteenthEditionOfficeOnline.xsl"),
        CiteStyle::Harvard => ("Harvard - Anglia", "\\HarvardAnglia2008OfficeOnline.xsl"),
        // Word has no Vancouver: its numbered style, ours kept in the name.
        CiteStyle::Vancouver => ("Vancouver", "\\IEEE2006OfficeOnline.xsl"),
    };
    let mut x = format!(r#"{HEADER}<b:Sources SelectedStyle="{xsl}" StyleName="{name}" xmlns:b="{NS}" xmlns="{NS}">"#);
    for s in &b.sources {
        let _ = write!(x, "<b:Source><b:Tag>{}</b:Tag><b:SourceType>{}</b:SourceType>", esc(&s.tag), kind_name(s.kind));
        let (people, eds) = (s.people(), s.editor_people());
        if !people.is_empty() || !eds.is_empty() {
            x.push_str("<b:Author>");
            for (role, people, all) in [("Author", &people, &s.authors), ("Editor", &eds, &s.editors)] {
                if people.is_empty() {
                    continue;
                }
                let _ = write!(x, "<b:{role}>");
                if role == "Author" && people.len() == 1 && people[0].1.is_empty() && all.split_whitespace().count() > 1 {
                    let _ = write!(x, "<b:Corporate>{}</b:Corporate>", esc(&people[0].0));
                } else {
                    x.push_str("<b:NameList>");
                    for (l, f) in people {
                        let _ = write!(x, "<b:Person><b:Last>{}</b:Last>", esc(l));
                        if !f.is_empty() {
                            let _ = write!(x, "<b:First>{}</b:First>", esc(f));
                        }
                        x.push_str("</b:Person>");
                    }
                    x.push_str("</b:NameList>");
                }
                let _ = write!(x, "</b:{role}>");
            }
            x.push_str("</b:Author>");
        }
        let journal = match s.kind {
            SourceKind::Web => "InternetSiteTitle",
            SourceKind::Thesis => "ThesisType",
            _ => "JournalName",
        };
        // A thesis without its type says it is one.
        let thesis = if s.kind == SourceKind::Thesis && s.journal.trim().is_empty() { "Thesis".to_string() } else { s.journal.clone() };
        let issue = if matches!(s.kind, SourceKind::Report | SourceKind::Thesis) { "StandardNumber" } else { "Issue" };
        let book = if s.kind == SourceKind::Conference { "ConferenceName" } else { "BookTitle" };
        let (ya, ma, da) = accessed_parts(&s.accessed);
        for (tag, v) in [
            ("Title", &s.title),
            ("Year", &s.year),
            ("City", &s.city),
            ("Publisher", &s.publisher),
            (journal, &thesis),
            ("Volume", &s.volume),
            (issue, &s.issue),
            ("Pages", &s.pages),
            ("URL", &s.url),
            ("Edition", &s.edition),
            (book, &s.book_title),
            ("DOI", &s.doi),
            ("YearAccessed", &ya),
            ("MonthAccessed", &ma),
            ("DayAccessed", &da),
        ] {
            if !v.is_empty() {
                let _ = write!(x, "<b:{tag}>{}</b:{tag}>", esc(v));
            }
        }
        x.push_str("</b:Source>");
    }
    x.push_str("</b:Sources>");
    z.add("customXml/item1.xml", x.as_bytes(), true);
    z.add("customXml/itemProps1.xml", format!(r#"{HEADER}<ds:datastoreItem ds:itemID="{{5B1E8A2C-4D3F-4E6A-9C1B-7A2D3E4F5A6B}}" xmlns:ds="http://schemas.openxmlformats.org/officeDocument/2006/customXml"><ds:schemaRefs><ds:schemaRef ds:uri="{NS}"/></ds:schemaRefs></ds:datastoreItem>"#).as_bytes(), true);
    z.add("customXml/_rels/item1.xml.rels", format!(r#"{HEADER}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXmlProps" Target="itemProps1.xml"/></Relationships>"#).as_bytes(), true);
    true
}
