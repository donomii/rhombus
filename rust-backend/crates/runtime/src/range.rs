//! Ascending exact-integer ranges and fresh list/string/range cursors.
use crate::{arity, number::Number, Error, Result, Site, Value};
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::ToPrimitive;
use std::{cell::RefCell, fmt, rc::Rc};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Range {
    start: BigInt,
    end: Option<BigInt>,
    inclusive: bool,
}

/// Constructor shapes supported by the closed native range binding forms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangePatternKind {
    FromTo,
    FromToInclusive,
    From,
}

/// Match represented bounds, without canonicalizing endpoints or iterating.
pub fn try_destructure_range(value: &Value, kind: RangePatternKind) -> Option<Vec<Value>> {
    let Value::Range(range) = value else {
        return None;
    };
    let matches = match kind {
        RangePatternKind::FromTo => range.end.is_some() && !range.inclusive,
        RangePatternKind::FromToInclusive => range.end.is_some() && range.inclusive,
        RangePatternKind::From => range.end.is_none(),
    };
    if !matches {
        return None;
    }
    let exact = |n: &BigInt| Value::Number(Number::Exact(BigRational::from_integer(n.clone())));
    let mut fields = vec![exact(&range.start)];
    if let Some(end) = &range.end {
        fields.push(exact(end));
    }
    Some(fields)
}

pub fn destructure_range(value: Value, kind: RangePatternKind, site: Site) -> Result<Vec<Value>> {
    try_destructure_range(&value, kind).ok_or_else(|| {
        Error::new("binding pattern expected the matching range constructor shape").at(site)
    })
}

fn integer(value: &Value) -> Result<BigInt> {
    match value {
        Value::Number(Number::Exact(n)) if n.is_integer() => Ok(n.to_integer()),
        _ => Err(Error::new("range expected an exact integer")),
    }
}

impl Range {
    pub(crate) fn new(start: &Value, end: &Value, inclusive: bool) -> Result<Self> {
        let start = integer(start)?;
        let end = integer(end)?;
        if start > end {
            return Err(Error::new(
                "range starting point must be less than or equal to ending point",
            ));
        }
        Ok(Self {
            start,
            end: Some(end),
            inclusive,
        })
    }
    pub(crate) fn from_start(start: &Value) -> Result<Self> {
        Ok(Self {
            start: integer(start)?,
            end: None,
            inclusive: false,
        })
    }
    /// Eager conversion has a separate budget from lazy iteration. Check the
    /// exact length before allocating or walking the range, including enormous
    /// endpoints whose difference is small.
    pub(crate) fn to_list(&self) -> Result<Vec<Value>> {
        const MAX_RANGE_LIST_LENGTH: usize = 1_000_000;
        let end = self
            .end
            .as_ref()
            .ok_or_else(|| Error::new("unbounded range is not listable"))?;
        let length = end - &self.start + BigInt::from(u8::from(self.inclusive));
        let length = length
            .to_usize()
            .filter(|&n| n <= MAX_RANGE_LIST_LENGTH)
            .ok_or_else(|| {
                Error::new("range list conversion exceeds the current limit (1000000 elements)")
            })?;
        let mut values = Vec::new();
        values
            .try_reserve_exact(length)
            .map_err(|_| Error::new("could not allocate range list"))?;
        let mut next = self.start.clone();
        for _ in 0..length {
            values.push(Value::Number(Number::Exact(BigRational::from_integer(
                next.clone(),
            ))));
            next += 1;
        }
        Ok(values)
    }
    /// Canonicalize range bounds for collection slicing, without
    /// enumerating the range or narrowing an unchecked exact integer.
    pub(crate) fn slice_bounds(&self, length: usize) -> Result<std::ops::Range<usize>> {
        if self.start < BigInt::from(0) {
            return Err(Error::new("slice range starting point must be nonnegative"));
        }
        let end = self
            .end
            .as_ref()
            .map(|end| end + BigInt::from(u8::from(self.inclusive)))
            .unwrap_or_else(|| BigInt::from(length));
        if end > BigInt::from(length) {
            return Err(Error::new("slice range exceeds collection length"));
        }
        let start = self
            .start
            .to_usize()
            .filter(|&start| start <= length)
            .ok_or_else(|| Error::new("slice range starting point is out of range"))?;
        let end = end
            .to_usize()
            .ok_or_else(|| Error::new("slice range ending point is out of range"))?;
        Ok(start..end)
    }
    // Compare represented bounds rather than enumerating integer members.
    // Empty ranges retain their position; inclusive/exclusive end bounds remain
    // distinct even when canonicalization would yield the same integer members.
    fn encloses(&self, other: &Self) -> bool {
        self.start <= other.start
            && match (&self.end, &other.end) {
                (None, _) => true,
                (Some(_), None) => false,
                (Some(end), Some(other_end)) => {
                    end > other_end || end == other_end && (self.inclusive || !other.inclusive)
                }
            }
    }
    fn extend_span(&mut self, other: &Self) {
        if other.start < self.start {
            self.start = other.start.clone();
        }
        match (&self.end, &other.end) {
            (None, _) => {}
            (Some(_), None) => {
                self.end = None;
                self.inclusive = false;
            }
            (Some(end), Some(other_end)) => match end.cmp(other_end) {
                std::cmp::Ordering::Less => {
                    self.end = Some(other_end.clone());
                    self.inclusive = other.inclusive;
                }
                std::cmp::Ordering::Equal => self.inclusive |= other.inclusive,
                std::cmp::Ordering::Greater => {}
            },
        }
    }
    // Keep the represented cut positions: touching exclusive ranges have an
    // empty intersection at that position rather than no intersection.
    fn restrict_intersection(&mut self, other: &Self) -> bool {
        if !self.is_connected(other) {
            return false;
        }
        if other.start > self.start {
            self.start = other.start.clone();
        }
        match (&self.end, &other.end) {
            (_, None) => {}
            (None, Some(end)) => {
                self.end = Some(end.clone());
                self.inclusive = other.inclusive;
            }
            (Some(end), Some(other_end)) => match end.cmp(other_end) {
                std::cmp::Ordering::Greater => {
                    self.end = Some(other_end.clone());
                    self.inclusive = other.inclusive;
                }
                std::cmp::Ordering::Equal => self.inclusive &= other.inclusive,
                std::cmp::Ordering::Less => {}
            },
        }
        true
    }
    fn is_connected(&self, other: &Self) -> bool {
        // Both supported starting bounds are inclusive. Touching endpoints
        // connect even when the ending bound excludes the touching point.
        self.end.as_ref().is_none_or(|end| end >= &other.start)
            && other.end.as_ref().is_none_or(|end| end >= &self.start)
    }
    fn includes(&self, value: &BigInt) -> bool {
        value >= &self.start
            && self
                .end
                .as_ref()
                .is_none_or(|end| value < end || self.inclusive && value == end)
    }
}

impl fmt::Display for Range {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(end) = &self.end {
            write!(
                f,
                "{} ..{} {}",
                self.start,
                if self.inclusive { "=" } else { "" },
                end
            )
        } else {
            write!(f, "{} ..", self.start)
        }
    }
}

pub(crate) fn contains(range: &Range, value: &Value) -> Result<bool> {
    Ok(range.includes(&integer(value)?))
}

pub(crate) fn method(range: &Rc<Range>, name: &str, args: &[Value]) -> Option<Result<Value>> {
    match name {
        "start" => Some(arity(args, 0).map(|()| {
            Value::Number(Number::Exact(BigRational::from_integer(
                range.start.clone(),
            )))
        })),
        "end" => Some(arity(args, 0).map(|()| {
            Value::Number(match &range.end {
                Some(end) => Number::Exact(BigRational::from_integer(end.clone())),
                None => Number::Inexact(f64::INFINITY),
            })
        })),
        "includes_start" => Some(arity(args, 0).map(|()| Value::Bool(true))),
        "includes_end" => Some(arity(args, 0).map(|()| Value::Bool(range.inclusive))),
        "canonicalize" => Some(arity(args, 0).map(|()| {
            // Already-canonical ranges retain their shared immutable storage.
            // Increment an inclusive exact endpoint without narrowing, floating
            // conversion, enumeration, or changing the original range.
            Value::Range(if range.inclusive {
                Rc::new(Range {
                    start: range.start.clone(),
                    end: range.end.as_ref().map(|end| end + 1),
                    inclusive: false,
                })
            } else {
                range.clone()
            })
        })),
        "is_empty" => Some(arity(args, 0).map(|()| {
            Value::Bool(
                !range.inclusive && range.end.as_ref().is_some_and(|end| &range.start == end),
            )
        })),
        "to_sequence" => Some((|| {
            arity(args, 0)?;
            Ok(range_sequence(range.clone(), BigInt::from(1)))
        })()),
        "step_by" => Some((|| {
            arity(args, 1)?;
            let error = || Error::new("range step_by expected a positive exact integer");
            let step = integer(&args[0]).map_err(|_| error())?;
            if step <= BigInt::from(0) {
                return Err(error());
            }
            Ok(range_sequence(range.clone(), step))
        })()),
        "to_list" => Some((|| {
            arity(args, 0)?;
            Ok(Value::list(range.to_list()?))
        })()),
        "contains" => Some((|| {
            arity(args, 1)?;
            Ok(Value::Bool(contains(range, &args[0])?))
        })()),
        _ => None,
    }
}

/// Immutable, reusable sequence description. Cursor position is never stored
/// here, so aliases and parallel/nested loop bindings iterate independently.
pub struct RangeSequence {
    range: Rc<Range>,
    step: BigInt,
}

fn range_sequence(range: Rc<Range>, step: BigInt) -> Value {
    Value::RangeSequence(Rc::new(RangeSequence { range, step }))
}

/// Identity-bearing wrapper around shared immutable UTF-8 storage.
pub struct StringSequence {
    text: Rc<str>,
}

pub(crate) fn string_sequence(text: Rc<str>) -> Value {
    Value::StringSequence(Rc::new(StringSequence { text }))
}

/// Identity-bearing reusable wrapper retaining immutable list storage.
pub struct ListSequence {
    values: Rc<Vec<Value>>,
}

pub(crate) fn list_sequence(values: Rc<Vec<Value>>) -> Value {
    Value::ListSequence(Rc::new(ListSequence { values }))
}

/// Identity-bearing reusable wrapper retaining shared binary storage.
pub struct BytesSequence {
    bytes: Value,
}

pub(crate) fn bytes_sequence(bytes: Rc<Vec<u8>>) -> Value {
    Value::BytesSequence(Rc::new(BytesSequence {
        bytes: Value::Bytes(bytes),
    }))
}

pub(crate) fn mutable_bytes_sequence(bytes: Rc<RefCell<Vec<u8>>>) -> Value {
    Value::BytesSequence(Rc::new(BytesSequence {
        bytes: Value::MutableBytes(bytes),
    }))
}

pub struct Sequence {
    state: State,
}

enum State {
    Bytes {
        bytes: Value,
        index: usize,
    },
    String {
        text: Rc<str>,
        byte: usize,
    },
    List {
        values: Rc<Vec<Value>>,
        index: usize,
    },
    Range {
        sequence: Rc<RangeSequence>,
        next: BigInt,
    },
}

/// Retain shared source storage, with an independent cursor for each
/// loop evaluation. Ranges never allocate an intermediate list or narrow bounds.
pub fn iteration_sequence(value: Value, site: Site) -> Result<Sequence> {
    let state =
        match value {
            bytes @ (Value::Bytes(_) | Value::MutableBytes(_)) => State::Bytes { bytes, index: 0 },
            Value::BytesSequence(sequence) => State::Bytes { bytes: sequence.bytes.clone(), index: 0 },
            Value::List(values) => State::List { values, index: 0 },
            Value::ListSequence(sequence) => State::List { values: sequence.values.clone(), index: 0 },
            Value::String(text) => State::String { text, byte: 0 },
            Value::StringSequence(sequence) => State::String { text: sequence.text.clone(), byte: 0 },
            Value::Range(range) => State::Range {
                next: range.start.clone(),
                sequence: Rc::new(RangeSequence {
                    range,
                    step: BigInt::from(1),
                }),
            },
            Value::RangeSequence(sequence) => State::Range {
                next: sequence.range.start.clone(),
                sequence,
            },
            _ => return Err(Error::new(
                "for expected a list, string, byte string or range sequence; other sequence types are not implemented",
            )
            .at(site)),
        };
    Ok(Sequence { state })
}

impl Iterator for Sequence {
    type Item = Value;
    fn next(&mut self) -> Option<Value> {
        match &mut self.state {
            State::Bytes { bytes, index } => {
                let value = *bytes.as_bytes().unwrap().get(*index)?;
                *index += 1;
                Some(Value::Number(Number::integer(usize::from(value))))
            }
            State::String { text, byte } => {
                // The offset starts at zero and advances by complete UTF-8
                // scalars only, keeping every cursor position on a boundary.
                let value = text[*byte..].chars().next()?;
                *byte += value.len_utf8();
                Some(Value::Char(value))
            }
            State::List { values, index } => {
                let value = values.get(*index)?.clone();
                *index += 1;
                Some(value)
            }
            State::Range { sequence, next } => {
                if !sequence.range.includes(next) {
                    return None;
                }
                let value = Value::Number(Number::Exact(BigRational::from_integer(next.clone())));
                *next += &sequence.step;
                Some(value)
            }
        }
    }
}
impl std::iter::FusedIterator for Sequence {}

fn as_range(value: &Value) -> Result<&Range> {
    match value {
        Value::Range(range) => Ok(range),
        _ => Err(Error::new("expected a range")),
    }
}

fn enclosure_chain<'a>(values: impl Iterator<Item = &'a Value>) -> Result<Value> {
    let mut previous: Option<&Range> = None;
    let mut enclosed = true;
    for value in values {
        // Validate every argument even after the chain becomes false.
        let range = as_range(value)?;
        if let Some(previous) = previous {
            enclosed &= previous.encloses(range);
        }
        previous = Some(range);
    }
    Ok(Value::Bool(enclosed))
}

pub(crate) fn native(name: &str, args: &[Value]) -> Result<Value> {
    match name {
        "Range.encloses" => enclosure_chain(args.iter()),
        "Range.span" => span(args.iter()),
        "Range.intersect" => intersect(args.iter()),
        "Range.is_connected" => {
            arity(args, 2)?;
            Ok(Value::Bool(
                as_range(&args[0])?.is_connected(as_range(&args[1])?),
            ))
        }
        _ => unreachable!(),
    }
}

pub(crate) fn operation_method(
    receiver: &Value,
    name: &str,
    args: &[Value],
) -> Option<Result<Value>> {
    match name {
        "span" => Some(span(std::iter::once(receiver).chain(args.iter()))),
        "intersect" => Some(intersect(std::iter::once(receiver).chain(args.iter()))),
        "encloses" => Some(enclosure_chain(
            std::iter::once(receiver).chain(args.iter()),
        )),
        "is_connected" => Some((|| {
            arity(args, 1)?;
            Ok(Value::Bool(
                as_range(receiver)?.is_connected(as_range(&args[0])?),
            ))
        })()),
        _ => None,
    }
}

fn span<'a>(mut values: impl Iterator<Item = &'a Value>) -> Result<Value> {
    let first = values
        .next()
        .ok_or_else(|| Error::new("expected at least 1 arguments; got 0"))?;
    let Value::Range(first) = first else {
        return Err(Error::new("expected a range"));
    };
    let mut result = first.clone();
    for value in values {
        // Still validate later inputs after an unbounded ending bound wins.
        let range = as_range(value)?;
        Rc::make_mut(&mut result).extend_span(range);
    }
    Ok(Value::Range(result))
}

fn intersect<'a>(mut values: impl Iterator<Item = &'a Value>) -> Result<Value> {
    let first = values
        .next()
        .ok_or_else(|| Error::new("expected at least 1 arguments; got 0"))?;
    let Value::Range(first) = first else {
        return Err(Error::new("expected a range"));
    };
    let mut result = Some(first.clone());
    for value in values {
        // Check all arguments even after a disjoint pair makes the result false.
        let range = as_range(value)?;
        if let Some(current) = &mut result {
            if !Rc::make_mut(current).restrict_intersection(range) {
                result = None;
            }
        }
    }
    Ok(result.map_or(Value::Bool(false), Value::Range))
}
