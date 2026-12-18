//! Reference libraries read into a document's sources: BibTeX (.bib),
//! RIS (.ris) and CSL JSON (.json), the formats Zotero, Mendeley,
//! EndNote and JabRef export.

use std::collections::HashMap;

use apex_doc::{Source, SourceKind};

/// The sources of a reference file, whichever of the formats it is (by
/// its content). Empty when it has none or isn't one of them.
pub fn read(bytes: &[u8]) -> Vec<Source> {
    let text = decode(bytes);
    let t = text.trim_start();
    if t.starts_with('[') || t.starts_with('{') {
        let v = csl_json(t);
        if !v.is_empty() {
            return v;
        }
    }
    if t.lines().any(|l| l.starts_with("TY  -")) {
        return ris(t);
    }
    bibtex(t)
}

/// UTF-8 (or UTF-16 with its mark); else the Windows code page old .bib
/// files are often in.
fn decode(bytes: &[u8]) -> String {
    if let Some((enc, n)) = encoding_rs::Encoding::for_bom(bytes) {
        return enc.decode_without_bom_handling(&bytes[n..]).0.into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned(),
    }
}

/// A tag worth keeping from the file (a citation key); others are made
/// anew from the author and the year.
fn tag_of(key: &str) -> String {
    let k = key.trim();
    if !k.is_empty() && k.chars().count() <= 40 && k.chars().all(|c| c.is_alphanumeric() || "_-:.+".contains(c)) { k.to_string() } else { String::new() }
}

/// The first run of four digits ("2020" of "2020-05-01", "c. 2020").
fn year_in(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    c.windows(4).find(|w| w.iter().all(char::is_ascii_digit)).map(|w| w.iter().collect()).unwrap_or_default()
}

fn person(last: &str, first: &str) -> String {
    let (l, f) = (squash(last), squash(first));
    if f.is_empty() { l } else { format!("{l}, {f}") }
}

/// Whitespace runs as one space; ';' (our author separator) as ','.
fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").replace(';', ",")
}

/// A DOI without the link or "doi:" before it.
fn doi_of(doi: &str) -> String {
    let d = doi.trim();
    d.trim_start_matches("https://doi.org/").trim_start_matches("http://doi.org/").trim_start_matches("https://dx.doi.org/").trim_start_matches("http://dx.doi.org/").trim_start_matches("doi:").trim().to_string()
}

// ---------------------------------------------------------------------------
// BibTeX

/// The entries of a BibTeX (or BibLaTeX) file.
pub fn bibtex(text: &str) -> Vec<Source> {
    let c: Vec<char> = text.chars().collect();
    let mut macros: HashMap<String, String> = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"]
        .iter()
        .map(|m| (m[..3].to_string(), format!("{}{}", m[..1].to_uppercase(), &m[1..])))
        .collect();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(at) = c.get(i..).and_then(|r| r.iter().position(|&x| x == '@')) {
        i += at + 1;
        let start = i;
        while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
            i += 1;
        }
        let ty: String = c[start..i].iter().collect::<String>().to_lowercase();
        skip_ws(&c, &mut i);
        let Some(&open) = c.get(i) else { break };
        if open != '{' && open != '(' {
            continue;
        }
        let close = if open == '{' { '}' } else { ')' };
        i += 1;
        match ty.as_str() {
            "comment" | "preamble" => {
                let mut depth = 1;
                while i < c.len() && depth > 0 {
                    match c[i] {
                        '{' | '(' if c[i] == open => depth += 1,
                        x if x == close => depth -= 1,
                        _ => {}
                    }
                    i += 1;
                }
            }
            "string" => {
                for (k, v) in fields(&c, &mut i, close, &macros) {
                    macros.insert(k, v);
                }
            }
            _ => {
                let ks = i;
                while i < c.len() && c[i] != ',' && c[i] != close {
                    i += 1;
                }
                let key: String = c[ks..i].iter().collect();
                let f: HashMap<String, String> = fields(&c, &mut i, close, &macros).into_iter().collect();
                if let Some(s) = bib_source(&ty, key.trim(), &f) {
                    out.push(s);
                }
            }
        }
    }
    out
}

fn skip_ws(c: &[char], i: &mut usize) {
    while *i < c.len() && c[*i].is_whitespace() {
        *i += 1;
    }
}

/// The "name = value" fields up to the entry's end (`close`), names in
/// lower case, values raw (braces kept, macros put in).
fn fields(c: &[char], i: &mut usize, close: char, macros: &HashMap<String, String>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    loop {
        while *i < c.len() && (c[*i].is_whitespace() || c[*i] == ',') {
            *i += 1;
        }
        if *i >= c.len() {
            return out;
        }
        if c[*i] == close {
            *i += 1;
            return out;
        }
        let ns = *i;
        while *i < c.len() && !c[*i].is_whitespace() && !matches!(c[*i], '=' | ',' | '{' | '}' | '"' | '(' | ')') {
            *i += 1;
        }
        let name: String = c[ns..*i].iter().collect::<String>().to_lowercase();
        skip_ws(c, i);
        if c.get(*i) != Some(&'=') || name.is_empty() {
            // Not a field: on to the next comma or the end.
            while *i < c.len() && c[*i] != ',' && c[*i] != close {
                if c[*i] == '@' {
                    return out;
                }
                *i += 1;
            }
            continue;
        }
        *i += 1;
        let mut value = String::new();
        loop {
            skip_ws(c, i);
            match c.get(*i) {
                Some('{') => {
                    *i += 1;
                    let s = *i;
                    let mut depth = 1;
                    while *i < c.len() {
                        match c[*i] {
                            '\\' => *i += 1,
                            '{' => depth += 1,
                            '}' => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            _ => {}
                        }
                        *i += 1;
                    }
                    value.extend(&c[s..(*i).min(c.len())]);
                    *i += 1;
                }
                Some('"') => {
                    *i += 1;
                    let s = *i;
                    let mut depth = 0;
                    while *i < c.len() && !(c[*i] == '"' && depth == 0) {
                        match c[*i] {
                            '\\' => *i += 1,
                            '{' => depth += 1,
                            '}' => depth -= 1,
                            _ => {}
                        }
                        *i += 1;
                    }
                    value.extend(&c[s..(*i).min(c.len())]);
                    *i += 1;
                }
                Some(_) => {
                    let s = *i;
                    while *i < c.len() && !c[*i].is_whitespace() && !matches!(c[*i], ',' | '#' | '}' | ')') {
                        *i += 1;
                    }
                    let w: String = c[s..*i].iter().collect();
                    value.push_str(macros.get(&w.to_lowercase()).map_or(&w, |m| m));
                }
                None => break,
            }
            skip_ws(c, i);
            if c.get(*i) == Some(&'#') {
                *i += 1;
                continue;
            }
            break;
        }
        out.push((name, value));
    }
}

fn bib_source(ty: &str, key: &str, f: &HashMap<String, String>) -> Option<Source> {
    let get = |k: &str| f.get(k).map(|v| delatex(v)).unwrap_or_default();
    let raw_url = |k: &str| f.get(k).map(|v| v.replace(['{', '}'], "").replace("\\_", "_").replace("\\%", "%").replace("\\&", "&").trim().to_string()).unwrap_or_default();
    let mut s = Source { tag: tag_of(key), authors: f.get("author").map(|a| bib_names(a)).unwrap_or_default(), editors: f.get("editor").map(|a| bib_names(a)).unwrap_or_default(), title: get("title"), ..Default::default() };
    s.edition = get("edition");
    s.issue = [get("number"), get("issue")].into_iter().find(|x| !x.is_empty()).unwrap_or_default();
    s.doi = doi_of(&raw_url("doi"));
    s.accessed = get("urldate");
    s.year = get("year");
    if s.year.is_empty() {
        s.year = year_in(&get("date"));
    }
    s.city = [get("address"), get("location")].into_iter().find(|x| !x.is_empty()).unwrap_or_default();
    s.publisher = get("publisher");
    s.volume = get("volume");
    s.pages = get("pages");
    s.url = raw_url("url");
    let journal = [get("journal"), get("journaltitle")].into_iter().find(|x| !x.is_empty()).unwrap_or_default();
    let howpublished = get("howpublished");
    if s.url.is_empty() && howpublished.starts_with("http") {
        s.url = howpublished.clone();
    }
    s.kind = match ty {
        "article" | "periodical" => {
            s.journal = journal;
            SourceKind::Article
        }
        "incollection" | "inreference" | "inbook" if !get("booktitle").is_empty() || ty != "inbook" => {
            s.book_title = get("booktitle");
            SourceKind::Chapter
        }
        "inproceedings" | "conference" => {
            s.book_title = get("booktitle");
            if s.publisher.is_empty() {
                s.publisher = get("organization");
            }
            SourceKind::Conference
        }
        "book" | "inbook" | "booklet" | "mvbook" | "collection" | "proceedings" | "reference" => SourceKind::Book,
        "techreport" | "report" => {
            if s.publisher.is_empty() {
                s.publisher = get("institution");
            }
            SourceKind::Report
        }
        "phdthesis" | "mastersthesis" | "thesis" => {
            if s.publisher.is_empty() {
                s.publisher = [get("school"), get("institution")].into_iter().find(|x| !x.is_empty()).unwrap_or_default();
            }
            s.journal = match (get("type"), ty) {
                (t, _) if !t.is_empty() => t,
                (_, "mastersthesis") => "Master's thesis".into(),
                _ => "Doctoral dissertation".into(),
            };
            SourceKind::Thesis
        }
        "online" | "www" | "electronic" | "webpage" => {
            s.journal = [get("organization"), journal].into_iter().find(|x| !x.is_empty()).unwrap_or_default();
            SourceKind::Web
        }
        _ => {
            if s.publisher.is_empty() {
                s.publisher = [get("school"), get("institution"), get("organization")].into_iter().find(|x| !x.is_empty()).unwrap_or_default();
            }
            if ty == "misc" && !s.url.is_empty() && s.publisher.is_empty() {
                s.journal = if howpublished.starts_with("http") { String::new() } else { howpublished };
                SourceKind::Web
            } else {
                SourceKind::Other
            }
        }
    };
    (!s.title.is_empty() || !s.authors.is_empty() || !s.editors.is_empty()).then_some(s)
}

/// BibTeX names ("Doe, John and {World Health Organization} and Jean de
/// la Fontaine") as ours: "Doe, John; World Health Organization; de la
/// Fontaine, Jean".
fn bib_names(raw: &str) -> String {
    let mut names = Vec::new();
    let mut cur = String::new();
    let mut depth = 0;
    let words: Vec<&str> = raw.split_inclusive(char::is_whitespace).collect();
    for w in words {
        let bare = w.trim();
        if depth == 0 && bare.eq_ignore_ascii_case("and") {
            names.push(std::mem::take(&mut cur));
            continue;
        }
        for ch in w.chars() {
            match ch {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
        }
        cur.push_str(w);
    }
    names.push(cur);
    let mut out = Vec::new();
    for n in names {
        let n = n.trim();
        if n.is_empty() || n.eq_ignore_ascii_case("others") {
            continue;
        }
        // A whole name in braces: an organization.
        if n.starts_with('{') && n.ends_with('}') && top_level(n).len() == 1 && n[1..n.len() - 1].chars().filter(|&c| c == '{').count() == n[1..n.len() - 1].chars().filter(|&c| c == '}').count() {
            out.push(squash(&delatex(n)));
            continue;
        }
        let parts = split_top(n, ',');
        let name = match parts.len() {
            1 => {
                let w = top_level(n);
                if w.len() == 1 {
                    squash(&delatex(&w[0]))
                } else {
                    // "First von Last": the "von" part (lower case) starts the last name.
                    let k = (1..w.len() - 1).find(|&k| w[k].trim_start_matches('{').chars().next().is_some_and(char::is_lowercase)).unwrap_or(w.len() - 1);
                    person(&delatex(&w[k..].join(" ")), &delatex(&w[..k].join(" ")))
                }
            }
            2 => person(&delatex(&parts[0]), &delatex(&parts[1])),
            _ => person(&format!("{} {}", delatex(&parts[0]), delatex(&parts[1])), &delatex(&parts[2..].join(" "))),
        };
        out.push(name);
    }
    out.join("; ")
}

/// The words of a name outside braces.
fn top_level(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0;
    for ch in s.chars() {
        match ch {
            '{' => depth += 1,
            '}' => depth -= 1,
            c if c.is_whitespace() && depth == 0 => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                continue;
            }
            _ => {}
        }
        cur.push(ch);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn split_top(s: &str, sep: char) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut depth = 0;
    for ch in s.chars() {
        match ch {
            '{' => depth += 1,
            '}' => depth -= 1,
            c if c == sep && depth == 0 => {
                out.push(String::new());
                continue;
            }
            _ => {}
        }
        out.last_mut().unwrap().push(ch);
    }
    out
}

/// LaTeX markup as plain text: accents ("{\'e}", "\~n") as letters,
/// commands ("\emph{x}") as their text, braces dropped, "--" as a dash.
pub fn delatex(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '\\' => {
                i += 1;
                let Some(&n) = c.get(i) else { break };
                if "'`^\"~=.".contains(n) || (n.is_ascii_alphabetic() && "cvuHkrdb".contains(n) && !c.get(i + 1).is_some_and(|x| x.is_ascii_alphabetic())) {
                    // An accent on the next letter: "\'e", "\'{e}", "\c c", "\v{s}".
                    i += 1;
                    while c.get(i).is_some_and(|x| *x == ' ' && n.is_ascii_alphabetic()) {
                        i += 1;
                    }
                    let braced = c.get(i) == Some(&'{');
                    if braced {
                        i += 1;
                    }
                    let mut base = c.get(i).copied().unwrap_or(' ');
                    if base == '\\' && c.get(i + 1).is_some_and(|x| *x == 'i' || *x == 'j') {
                        i += 1;
                        base = c[i];
                    }
                    i += 1;
                    if braced && c.get(i) == Some(&'}') {
                        i += 1;
                    }
                    out.push_str(&accent(n, base));
                    continue;
                }
                if n.is_ascii_alphabetic() {
                    let s = i;
                    while i < c.len() && c[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    let name: String = c[s..i].iter().collect();
                    let named = match name.as_str() {
                        "ss" => "ß",
                        "o" => "ø",
                        "O" => "Ø",
                        "ae" => "æ",
                        "AE" => "Æ",
                        "oe" => "œ",
                        "OE" => "Œ",
                        "aa" => "å",
                        "AA" => "Å",
                        "l" => "ł",
                        "L" => "Ł",
                        "i" => "ı",
                        "textendash" => "\u{2013}",
                        "textemdash" => "\u{2014}",
                        "ldots" | "dots" | "textellipsis" => "\u{2026}",
                        "textquoteright" => "\u{2019}",
                        "textquoteleft" => "\u{2018}",
                        "S" => "§",
                        "textregistered" => "®",
                        "copyright" | "textcopyright" => "©",
                        _ => "",
                    };
                    out.push_str(named);
                    // A command word ends at a space it eats.
                    if !named.is_empty() && c.get(i) == Some(&' ') {
                        i += 1;
                    }
                    continue;
                }
                // "\&", "\%", "\$", "\_", "\#", "\{", "\}", "\\".
                out.push(if n == '\\' { ' ' } else { n });
                i += 1;
            }
            '{' | '}' => i += 1,
            '~' => {
                out.push(' ');
                i += 1;
            }
            '-' if c.get(i + 1) == Some(&'-') => {
                if c.get(i + 2) == Some(&'-') {
                    out.push('\u{2014}');
                    i += 3;
                } else {
                    out.push('\u{2013}');
                    i += 2;
                }
            }
            '$' => i += 1,
            ch => {
                out.push(ch);
                i += 1;
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A letter with a LaTeX accent: the composed letter when there is one,
/// else the letter and the combining mark.
fn accent(a: char, base: char) -> String {
    let table: &[(char, &str, &str)] = &[
        ('\'', "aeiouyAEIOUYcnszCNSZlLrR", "áéíóúýÁÉÍÓÚÝćńśźĆŃŚŹĺĹŕŔ"),
        ('`', "aeiouAEIOU", "àèìòùÀÈÌÒÙ"),
        ('^', "aeiouAEIOUcgCGsS", "âêîôûÂÊÎÔÛĉĝĈĜŝŜ"),
        ('"', "aeiouyAEIOUY", "äëïöüÿÄËÏÖÜŸ"),
        ('~', "anoANO", "ãñõÃÑÕ"),
        ('c', "csCStT", "çşÇŞţŢ"),
        ('v', "csznrdteCSZNRDTE", "čšžňřďťěČŠŽŇŘĎŤĚ"),
        ('u', "agAG", "ăğĂĞ"),
        ('H', "ouOU", "őűŐŰ"),
        ('=', "aeiouAEIOU", "āēīōūĀĒĪŌŪ"),
        ('.', "zeZIE", "żėŻİĖ"),
        ('k', "aeAE", "ąęĄĘ"),
        ('r', "auAU", "åůÅŮ"),
    ];
    if let Some((_, from, to)) = table.iter().find(|x| x.0 == a)
        && let Some(k) = from.chars().position(|x| x == base)
        && let Some(ch) = to.chars().nth(k)
    {
        return ch.to_string();
    }
    let mark = match a {
        '\'' => '\u{301}',
        '`' => '\u{300}',
        '^' => '\u{302}',
        '"' => '\u{308}',
        '~' => '\u{303}',
        'c' => '\u{327}',
        'v' => '\u{30C}',
        'u' => '\u{306}',
        'H' => '\u{30B}',
        '=' => '\u{304}',
        '.' => '\u{307}',
        'k' => '\u{328}',
        'r' => '\u{30A}',
        'd' => '\u{323}',
        _ => '\u{331}',
    };
    format!("{base}{mark}")
}

// ---------------------------------------------------------------------------
// RIS

/// The references of a RIS file.
pub fn ris(text: &str) -> Vec<Source> {
    let mut out = Vec::new();
    let mut rec: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let line = line.trim_end();
        let (Some(tag), Some(rest)) = (line.get(..2), line.get(2..)) else { continue };
        if !rest.starts_with("  -") || !tag.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) {
            continue;
        }
        let value = rest[3..].trim().to_string();
        match tag {
            "TY" => rec = vec![(tag.into(), value)],
            "ER" => {
                if let Some(s) = ris_source(&rec) {
                    out.push(s);
                }
                rec.clear();
            }
            _ => rec.push((tag.into(), value)),
        }
    }
    out
}

fn ris_source(rec: &[(String, String)]) -> Option<Source> {
    let first = |tags: &[&str]| tags.iter().find_map(|t| rec.iter().find(|x| x.0 == *t && !x.1.is_empty()).map(|x| x.1.clone())).unwrap_or_default();
    let all = |tags: &[&str]| rec.iter().filter(|x| tags.contains(&x.0.as_str()) && !x.1.is_empty()).map(|x| x.1.clone()).collect::<Vec<_>>();
    let ty = first(&["TY"]);
    let names = |v: Vec<String>| -> String {
        v.iter()
        .map(|a| {
            // "Last, First, Suffix"
            let p: Vec<&str> = a.splitn(3, ',').map(str::trim).collect();
            match p.as_slice() {
                [l] => squash(l),
                [l, f] => person(l, f),
                [l, f, sx] => person(&format!("{l} {sx}"), f),
                _ => String::new(),
            }
        })
            .filter(|a| !a.is_empty())
            .collect::<Vec<_>>()
            .join("; ")
    };
    // In a chapter A2 are the book's editors; in a book, its series' ones.
    let editors = if ty == "BOOK" { all(&["ED"]) } else { all(&["A2", "ED"]) };
    let mut s = Source { tag: tag_of(&first(&["ID"])), authors: names(all(&["AU", "A1"])), editors: names(editors), title: first(&["TI", "T1", "CT", "BT"]), ..Default::default() };
    s.edition = first(&["ET"]);
    s.issue = first(&["IS"]);
    s.doi = doi_of(&first(&["DO"]));
    s.accessed = first(&["Y2"]);
    s.year = year_in(&first(&["PY", "Y1", "DA"]));
    s.city = first(&["CY", "PP"]);
    s.publisher = first(&["PB"]);
    s.volume = first(&["VL"]);
    let (sp, ep) = (first(&["SP"]), first(&["EP"]));
    s.pages = if !ep.is_empty() && !sp.contains(['-', '\u{2013}']) { format!("{sp}\u{2013}{ep}") } else { sp };
    s.url = first(&["UR", "LK", "L2"]);
    s.kind = match ty.as_str() {
        "BOOK" | "EBOOK" | "EDBOOK" | "CTLG" => SourceKind::Book,
        "JOUR" | "EJOUR" | "MGZN" | "NEWS" | "JFULL" | "ABST" | "INPR" => {
            s.journal = first(&["T2", "JF", "JO", "JA", "J2"]);
            SourceKind::Article
        }
        "CHAP" | "ECHAP" => {
            s.book_title = first(&["T2", "BT"]);
            SourceKind::Chapter
        }
        "CPAPER" | "CONF" => {
            s.book_title = first(&["T2", "BT", "JF", "JO"]);
            SourceKind::Conference
        }
        "THES" => {
            s.journal = first(&["M3"]);
            if s.journal.is_empty() {
                s.journal = "Doctoral dissertation".into();
            }
            SourceKind::Thesis
        }
        "ELEC" | "WEB" | "BLOG" | "ICOMM" => {
            s.journal = first(&["T2", "PB"]);
            SourceKind::Web
        }
        "RPRT" | "GOVDOC" => {
            if s.issue.is_empty() {
                s.issue = first(&["SN", "M1"]);
            }
            SourceKind::Report
        }
        _ => SourceKind::Other,
    };
    (!s.title.is_empty() || !s.authors.is_empty() || !s.editors.is_empty()).then_some(s)
}

// ---------------------------------------------------------------------------
// CSL JSON

/// The items of a CSL JSON file (an array of items, or one).
pub fn csl_json(text: &str) -> Vec<Source> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { return Vec::new() };
    let items = match &v {
        serde_json::Value::Array(a) => a.iter().collect::<Vec<_>>(),
        serde_json::Value::Object(o) => match o.get("items") {
            Some(serde_json::Value::Array(a)) => a.iter().collect(),
            _ => vec![&v],
        },
        _ => Vec::new(),
    };
    items.into_iter().filter_map(csl_source).collect()
}

fn csl_str(v: Option<&serde_json::Value>) -> String {
    match v {
        Some(serde_json::Value::String(s)) => strip_tags(s.trim()),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        Some(serde_json::Value::Array(a)) => a.first().map(|x| csl_str(Some(x))).unwrap_or_default(),
        _ => String::new(),
    }
}

/// CSL's rich text ("<i>Homo</i> sapiens") as plain text.
fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(k) = rest.find('<') {
        out.push_str(&rest[..k]);
        let after = &rest[k + 1..];
        match after.find('>') {
            Some(e) if after.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/') => rest = &after[e + 1..],
            _ => {
                out.push('<');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn csl_source(item: &serde_json::Value) -> Option<Source> {
    let o = item.as_object()?;
    let get = |k: &str| csl_str(o.get(k));
    let names = |k: &str| -> Vec<String> {
        let Some(serde_json::Value::Array(a)) = o.get(k) else { return Vec::new() };
        a.iter()
            .filter_map(|n| {
                let n = n.as_object()?;
                let f = |k: &str| csl_str(n.get(k));
                if !f("literal").is_empty() {
                    return Some(squash(&f("literal")));
                }
                let last = [f("non-dropping-particle"), f("family")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ");
                let last = if f("suffix").is_empty() { last } else { format!("{last} {}", f("suffix")) };
                let first = [f("given"), f("dropping-particle")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ");
                (!last.is_empty() || !first.is_empty()).then(|| if last.is_empty() { squash(&first) } else { person(&last, &first) })
            })
            .collect()
    };
    let authors = names("author");
    let key = [get("citation-key"), get("citationKey"), get("id")].into_iter().find(|k| !tag_of(k).is_empty()).unwrap_or_default();
    let mut s = Source { tag: tag_of(&key), authors: authors.join("; "), editors: names("editor").join("; "), title: get("title"), ..Default::default() };
    s.edition = get("edition");
    s.issue = [get("issue"), get("number")].into_iter().find(|x| !x.is_empty()).unwrap_or_default();
    s.doi = doi_of(&get("DOI"));
    s.accessed = match o.get("accessed") {
        Some(serde_json::Value::Object(d)) => match d.get("date-parts") {
            Some(serde_json::Value::Array(p)) => p.first().and_then(|x| x.as_array()).map(|x| x.iter().map(|v| csl_str(Some(v))).collect::<Vec<_>>()).map(|v| match v.as_slice() {
                [y, m, d, ..] => format!("{y}-{:0>2}-{:0>2}", m, d),
                v => v.join("-"),
            }).unwrap_or_default(),
            _ => [csl_str(d.get("raw")), csl_str(d.get("literal"))].concat(),
        },
        other => csl_str(other),
    };
    s.year = match o.get("issued") {
        Some(serde_json::Value::Object(d)) => match d.get("date-parts") {
            Some(serde_json::Value::Array(p)) => p.first().and_then(|x| x.as_array()).and_then(|x| x.first()).map(|y| csl_str(Some(y))).unwrap_or_default(),
            _ => year_in(&[csl_str(d.get("raw")), csl_str(d.get("literal"))].concat()),
        },
        other => year_in(&csl_str(other)),
    };
    s.city = [get("publisher-place"), get("event-place")].into_iter().find(|x| !x.is_empty()).unwrap_or_default();
    s.publisher = get("publisher");
    s.volume = get("volume");
    s.pages = get("page");
    s.url = get("URL");
    let container = get("container-title");
    s.kind = match get("type").as_str() {
        "book" | "classic" => SourceKind::Book,
        "article-journal" | "article-magazine" | "article-newspaper" | "article" | "review" | "review-book" => {
            s.journal = container;
            SourceKind::Article
        }
        "chapter" | "entry-encyclopedia" | "entry-dictionary" => {
            s.book_title = container;
            SourceKind::Chapter
        }
        "paper-conference" => {
            s.book_title = container;
            SourceKind::Conference
        }
        "thesis" => {
            s.journal = get("genre");
            if s.journal.is_empty() {
                s.journal = "Doctoral dissertation".into();
            }
            SourceKind::Thesis
        }
        "webpage" | "post" | "post-weblog" => {
            s.journal = container;
            SourceKind::Web
        }
        "report" => SourceKind::Report,
        _ => SourceKind::Other,
    };
    (!s.title.is_empty() || !s.authors.is_empty() || !s.editors.is_empty()).then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bibtex_entries() {
        let bib = r#"
% A comment line
@string{ jstuff = "Journal of {S}tuff" }
@comment{ not an entry @book{x, title={no}} }
@Article{Doe2020,
  author = {Doe, John Paul and Roe, Ann and others},
  title = {On {R}ust \& {C}: a {\'e}tude},
  journal = jstuff,
  year = 2020,
  volume = "12",
  pages = {101--109},
  doi = {10.1000/xyz},
}
@book{ gm,
  author = "Gabriel Garc{\'\i}a M{\'a}rquez and {World Health Organization} and Jean de la Fontaine",
  title = "Cien a\~{n}os de soledad",
  publisher = {Sudamericana}, address = {Buenos Aires},
  date = {1967-05-30}
}
@inproceedings{conf1, author={Smith, Jr., Al}, title={Talk}, booktitle={Proc. X}, year={2001}}
@misc{site, author={{Acme Inc.}}, title={Home}, howpublished={\url{https://acme.test/a_b}}, year={2024}}
@techreport{tr, title={TR}, institution={MIT}, year={1999}}
@incollection{ch, author={Doe, J.}, editor={Ed, Eve and Roe, Al}, title={Ch}, booktitle={The Book}, edition={2}, pages={3--9}, year={2010}}
@phdthesis{th, author={Doe, J.}, title={Th}, school={Univ. X}, year={2015}}
@mastersthesis{ms, author={Doe, J.}, title={Ms}, school={Univ. Y}, year={2016}}
@article{iss, author={Doe, J.}, title={A}, journal={J}, number={3}, urldate={2024-05-01}}
"#;
        let v = bibtex(bib);
        assert_eq!(v.len(), 9);
        let a = &v[0];
        assert_eq!((a.tag.as_str(), a.kind), ("Doe2020", SourceKind::Article));
        assert_eq!(a.authors, "Doe, John Paul; Roe, Ann");
        assert_eq!(a.title, "On Rust & C: a étude");
        assert_eq!(a.journal, "Journal of Stuff");
        assert_eq!((a.year.as_str(), a.volume.as_str(), a.pages.as_str()), ("2020", "12", "101\u{2013}109"));
        assert_eq!((a.doi.as_str(), a.url.as_str()), ("10.1000/xyz", ""));
        let b = &v[1];
        assert_eq!(b.kind, SourceKind::Book);
        // As BibTeX reads them: without a comma, the last word is the last name.
        assert_eq!(b.authors, "Márquez, Gabriel García; World Health Organization; de la Fontaine, Jean");
        assert_eq!((b.title.as_str(), b.year.as_str(), b.city.as_str(), b.publisher.as_str()), ("Cien años de soledad", "1967", "Buenos Aires", "Sudamericana"));
        assert_eq!((v[2].authors.as_str(), v[2].book_title.as_str(), v[2].kind), ("Smith Jr., Al", "Proc. X", SourceKind::Conference));
        assert_eq!((v[3].authors.as_str(), v[3].url.as_str(), v[3].kind), ("Acme Inc.", "https://acme.test/a_b", SourceKind::Web));
        assert_eq!((v[4].publisher.as_str(), v[4].kind), ("MIT", SourceKind::Report));
        let ch = &v[5];
        assert_eq!((ch.kind, ch.editors.as_str(), ch.book_title.as_str(), ch.edition.as_str(), ch.pages.as_str()), (SourceKind::Chapter, "Ed, Eve; Roe, Al", "The Book", "2", "3\u{2013}9"));
        assert_eq!((v[6].kind, v[6].publisher.as_str(), v[6].journal.as_str()), (SourceKind::Thesis, "Univ. X", "Doctoral dissertation"));
        assert_eq!(v[7].journal, "Master's thesis");
        assert_eq!((v[8].issue.as_str(), v[8].accessed.as_str()), ("3", "2024-05-01"));
        assert!(bibtex("no entries here").is_empty());
        // Broken input doesn't panic.
        for cut in 0..bib.chars().count() {
            let _ = bibtex(&bib.chars().take(cut).collect::<String>());
        }
    }

    #[test]
    fn delatex_markup() {
        assert_eq!(delatex(r#"\emph{Big} {\"O}sterreich \ss{} \v{S}koda \c cedilla"#), "Big Österreich ß Škoda çedilla");
        assert_eq!(delatex(r"pp.~1---2 100\% {\i}"), "pp. 1\u{2014}2 100% ı");
    }

    #[test]
    fn ris_records() {
        let ris_text = "TY  - JOUR\r\nAU  - Doe, John\r\nAU  - Roe, Ann\r\nTI  - On X\r\nT2  - J. Stuff\r\nPY  - 2020/05/01/\r\nVL  - 4\r\nIS  - 2\r\nSP  - 1\r\nEP  - 9\r\nDO  - https://doi.org/10.1/abc\r\nER  - \r\nTY  - CHAP\r\nAU  - Doe, J.\r\nA2  - Ed, Eve\r\nTI  - Ch\r\nT2  - The Book\r\nET  - 3\r\nER  - \r\nTY  - THES\r\nAU  - Doe, J.\r\nTI  - Th\r\nPB  - Univ. X\r\nM3  - Master's thesis\r\nER  - \r\n\r\nTY  - BOOK\r\nAU  - World Health Organization\r\nTI  - Report\r\nT2  - A series\r\nCY  - Geneva\r\nPB  - WHO\r\nPY  - 2019\r\nER  - \r\nTY  - ELEC\r\nTI  - Page\r\nUR  - https://x.test\r\nER  -\r\n";
        let v = ris(ris_text);
        assert_eq!(v.len(), 5);
        assert_eq!((v[0].kind, v[0].authors.as_str(), v[0].journal.as_str(), v[0].year.as_str(), v[0].pages.as_str()), (SourceKind::Article, "Doe, John; Roe, Ann", "J. Stuff", "2020", "1\u{2013}9"));
        assert_eq!((v[0].issue.as_str(), v[0].doi.as_str()), ("2", "10.1/abc"));
        assert_eq!((v[1].kind, v[1].editors.as_str(), v[1].book_title.as_str(), v[1].edition.as_str()), (SourceKind::Chapter, "Ed, Eve", "The Book", "3"));
        assert_eq!((v[2].kind, v[2].journal.as_str(), v[2].publisher.as_str()), (SourceKind::Thesis, "Master's thesis", "Univ. X"));
        assert_eq!((v[3].kind, v[3].authors.as_str(), v[3].journal.as_str(), v[3].city.as_str()), (SourceKind::Book, "World Health Organization", "", "Geneva"));
        assert_eq!((v[4].kind, v[4].url.as_str()), (SourceKind::Web, "https://x.test"));
        assert_eq!(read(ris_text.as_bytes()).len(), 5);
    }

    #[test]
    fn csl_json_items() {
        let j = r#"[
 {"id": "http://zotero.org/users/1/items/AB", "citation-key": "doe2020", "type": "article-journal", "title": "On <i>Homo</i> sapiens",
  "container-title": "Nature", "volume": 4, "page": "1-9", "DOI": "10.1/x",
  "author": [{"family": "Doe", "given": "John"}, {"family": "Gogh", "given": "Vincent", "non-dropping-particle": "van"}, {"literal": "The Team"}],
  "issued": {"date-parts": [[2020, 5]]}, "issue": "7", "accessed": {"date-parts": [[2024, 5, 1]]}},
 {"id": "item 2", "type": "book", "title": "B", "editor": [{"family": "Ed", "given": "E."}], "publisher": "P", "publisher-place": "Rome", "issued": {"raw": "c. 1999"}, "edition": 2},
 {"id": "c", "type": "chapter", "title": "Ch", "container-title": "Book", "author": [{"family": "Doe", "given": "J."}]},
 {"id": "p", "type": "paper-conference", "title": "P", "container-title": "Proc.", "author": [{"family": "Doe", "given": "J."}]},
 {"id": "t", "type": "thesis", "genre": "PhD thesis", "title": "T", "publisher": "Univ", "author": [{"family": "Doe", "given": "J."}]}
]"#;
        let v = csl_json(j);
        assert_eq!(v.len(), 5);
        assert_eq!((v[0].tag.as_str(), v[0].kind, v[0].title.as_str()), ("doe2020", SourceKind::Article, "On Homo sapiens"));
        assert_eq!(v[0].authors, "Doe, John; van Gogh, Vincent; The Team");
        assert_eq!((v[0].journal.as_str(), v[0].volume.as_str(), v[0].year.as_str(), v[0].doi.as_str()), ("Nature", "4", "2020", "10.1/x"));
        assert_eq!((v[0].issue.as_str(), v[0].accessed.as_str()), ("7", "2024-05-01"));
        assert_eq!((v[1].tag.as_str(), v[1].authors.as_str(), v[1].editors.as_str(), v[1].year.as_str(), v[1].city.as_str(), v[1].edition.as_str()), ("", "", "Ed, E.", "1999", "Rome", "2"));
        assert_eq!((v[2].kind, v[2].book_title.as_str()), (SourceKind::Chapter, "Book"));
        assert_eq!((v[3].kind, v[3].book_title.as_str()), (SourceKind::Conference, "Proc."));
        assert_eq!((v[4].kind, v[4].journal.as_str()), (SourceKind::Thesis, "PhD thesis"));
        assert_eq!(read(j.as_bytes()).len(), 5);
        // UTF-16 with its mark, and Latin-1.
        let mut u16 = vec![0xFF, 0xFE];
        u16.extend("@book{k, title={Año}}".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(read(&u16)[0].title, "Año");
        assert_eq!(read(b"@book{k, title={A\xF1o}}")[0].title, "Año");
    }
}
