//! Exact-match lookups (VLOOKUP FALSE, MATCH 0, XLOOKUP) over the same
//! range again and again: a hash of the range's values, made the second
//! time it is searched and kept while the cells can't change (one
//! formula, or a batch of formulas calculated at once; see `Scope`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::{EvalContext, array_charge};
use crate::addr::Range;
use crate::value::Value;

/// Ranges smaller than this are searched cell by cell.
const MIN_CELLS: u64 = 64;

/// A value as exact matching compares it: numbers by value, text without
/// case (as `cmp_text_ci`), logicals; other kinds never match a key.
#[derive(Hash, PartialEq, Eq)]
enum Key {
    N(u64),
    T(Box<str>),
    B(bool),
}

fn key_of(v: &Value) -> Option<Key> {
    match v {
        Value::Number(n) if n.is_nan() => None,
        // -0 and 0 are equal.
        Value::Number(n) => Some(Key::N(if *n == 0.0 { 0 } else { n.to_bits() })),
        Value::Text(t) => Some(Key::T(t.chars().flat_map(char::to_lowercase).collect::<String>().into())),
        Value::Bool(b) => Some(Key::B(*b)),
        _ => None,
    }
}

/// The first and last position of each value of a range.
#[derive(Default)]
struct Index {
    at: HashMap<Key, (u32, u32)>,
    /// Where NaN numbers are (they compare equal to every number).
    nan: Option<(u32, u32)>,
}

fn widen(e: &mut Option<(u32, u32)>, pos: u32) {
    *e = Some(e.map_or((pos, pos), |(a, b)| (a.min(pos), b.max(pos))));
}

enum Slot {
    /// Searched once: the next search makes the index.
    Seen,
    Made(Rc<Index>),
    /// Over the formula's budget: searched cell by cell (which stops).
    Failed,
}

type Ranges = HashMap<(usize, usize, Range), Slot>;

thread_local! {
    /// The indexes of this thread, while a `Scope` is open.
    static INDEXES: RefCell<Option<Ranges>> = const { RefCell::new(None) };
}

/// While one is alive the cells read don't change: indexes made are kept
/// until the outermost one ends.
pub(crate) struct Scope(bool);

impl Scope {
    pub(crate) fn new() -> Scope {
        Scope(INDEXES.with(|i| {
            let mut i = i.borrow_mut();
            let outer = i.is_none();
            if outer {
                *i = Some(HashMap::new());
            }
            outer
        }))
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        if self.0 {
            INDEXES.with(|i| *i.borrow_mut() = None);
        }
    }
}

/// The first and last positions of `key` in single row or column `r` of
/// `sheet`, compared exactly (no wildcards): `Some(None)` when it is not
/// there, `None` when there is no index to tell (the caller searches).
pub(crate) fn find(ctx: &dyn EvalContext, sheet: usize, r: Range, key: &Value) -> Option<Option<(u32, u32)>> {
    if r.cell_count() < MIN_CELLS || (r.rows() != 1 && r.cols() != 1) {
        return None;
    }
    let k = key_of(key)?;
    let id = (std::ptr::from_ref(ctx).cast::<()>() as usize, sheet, r);
    let index = INDEXES.with(|i| {
        let mut i = i.borrow_mut();
        let map = i.as_mut()?;
        match map.get(&id) {
            None => {
                map.insert(id, Slot::Seen);
                None
            }
            Some(Slot::Made(x)) => Some(x.clone()),
            Some(Slot::Failed) => None,
            Some(Slot::Seen) => {
                let made = make(ctx, sheet, &r);
                map.insert(id, made.clone().map_or(Slot::Failed, Slot::Made));
                made
            }
        }
    })?;
    let hit = index.at.get(&k).copied();
    Some(match (hit, matches!(k, Key::N(_)).then_some(index.nan).flatten()) {
        (Some((a, b)), Some((x, y))) => Some((a.min(x), b.max(y))),
        (a, b) => a.or(b),
    })
}

fn make(ctx: &dyn EvalContext, sheet: usize, r: &Range) -> Option<Rc<Index>> {
    let mut index = Index::default();
    let mut n = 0usize;
    // Empty cells are not visited: no key finds them.
    ctx.for_each(sheet, r, &mut |c, v| {
        n += 1;
        let pos = (c.row - r.start.row) + (c.col - r.start.col);
        match key_of(v) {
            Some(k) => {
                let e = index.at.entry(k).or_insert((pos, pos));
                *e = (e.0.min(pos), e.1.max(pos));
            }
            None if matches!(v, Value::Number(x) if x.is_nan()) => widen(&mut index.nan, pos),
            None => {}
        }
    });
    array_charge(n.max(1)).then(|| Rc::new(index))
}
