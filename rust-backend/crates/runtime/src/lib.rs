//! Runtime for the initial native Rhombus subset. No Racket/Scheme linkage.
pub mod number;
pub mod range;
pub use range::iteration_sequence;
mod bytes;
mod character;
mod fold_data;
mod grapheme_data;
mod letter_data;
mod numeric_data;
mod string;

use num_traits::{Signed, ToPrimitive};
use number::Number;
use std::{
    cell::{Ref, RefCell},
    collections::HashMap,
    fmt,
    io::Write,
    rc::Rc,
};

pub type Result<T> = std::result::Result<T, Error>;
pub type EnvId = usize;
pub type KeywordArgs = Vec<(&'static str, Value)>;
pub type Code = fn(&mut Runtime<'_>, EnvId, Vec<Value>) -> Result<Step>;

/// A compiled function either finishes or transfers control to another call.
/// Tail transfers are driven by Runtime::call without another Rust stack frame.
pub enum Step {
    Return(Value),
    TailCall {
        function: Value,
        args: Vec<Value>,
        site: Site,
    },
    CheckedTailCall {
        function: Value,
        args: Vec<Value>,
        site: Site,
        /// Result predicates for this transfer, innermost first.
        checks: Vec<(&'static str, Site)>,
    },
    KeywordTailCall {
        function: Value,
        args: Vec<Value>,
        keywords: KeywordArgs,
        site: Site,
    },
    CheckedKeywordTailCall {
        function: Value,
        args: Vec<Value>,
        keywords: KeywordArgs,
        site: Site,
        checks: Vec<(&'static str, Site)>,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct Site {
    pub file: &'static str,
    pub line: usize,
    pub column: usize,
}

#[derive(Clone, Debug)]
pub struct Error {
    pub message: String,
    pub site: Option<Site>,
}

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            site: None,
        }
    }
    pub fn at(mut self, site: Site) -> Self {
        if self.site.is_none() {
            self.site = Some(site);
        }
        self
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(s) = self.site {
            write!(f, "{}:{}:{}: ", s.file, s.line, s.column)?;
        }
        write!(f, "{}", self.message)
    }
}
impl std::error::Error for Error {}

#[derive(Clone)]
pub enum Value {
    Number(Number),
    Bool(bool),
    String(Rc<str>),
    Bytes(Rc<Vec<u8>>),
    MutableBytes(Rc<RefCell<Vec<u8>>>),
    Char(char),
    Symbol(Rc<str>),
    UninternedSymbol(Rc<str>),
    UnreadableSymbol(Rc<str>),
    Keyword(Rc<str>),
    List(Rc<Vec<Value>>),
    Box(Rc<BoxValue>),
    Range(Rc<range::Range>),
    RangeSequence(Rc<range::RangeSequence>),
    StringSequence(Rc<range::StringSequence>),
    ListSequence(Rc<range::ListSequence>),
    BytesSequence(Rc<range::BytesSequence>),
    Function(Rc<Function>),
    Composed(Rc<ComposedFunction>),
    Module(Rc<Module>),
    Builtin(&'static str),
    Void,
}

/// A cell's mutability is fixed at construction. Snapshotting clones the
/// field value, not its reachable graph; private storage prevents writes from
/// bypassing the runtime's mutability check.
pub struct BoxValue {
    contents: RefCell<Value>,
    mutable: bool,
}

impl BoxValue {
    fn new(contents: Value, mutable: bool) -> Rc<Self> {
        Rc::new(Self {
            contents: RefCell::new(contents),
            mutable,
        })
    }
}

pub struct Module {
    exports: HashMap<String, Export>,
}

enum Export {
    Binding(EnvId),
    Native(&'static str),
    Constant(Value),
}

// Handles retain arity and identity without recursively owning composition
// operands. The runtime arena owns those operands, like closure environments.
pub struct ComposedFunction {
    index: usize,
    keywords: &'static [&'static str],
    required: usize,
    arity: Option<usize>,
}

struct Composition {
    post: Value,
    pre: Value,
}

pub struct Function {
    /// Maximum positional arity; None means unbounded for a rest function.
    pub arity: Option<usize>,
    pub required: usize,
    pub captured: EnvId,
    pub code: Code,
}

impl Value {
    pub fn number(s: &str) -> Result<Self> {
        Number::parse(s).map(Self::Number)
    }
    pub fn bytes(bytes: Vec<u8>) -> Self {
        Self::Bytes(Rc::new(bytes))
    }
    pub fn mutable_bytes(bytes: Vec<u8>) -> Self {
        Self::MutableBytes(Rc::new(RefCell::new(bytes)))
    }
    fn is_bytes(&self) -> bool {
        matches!(self, Self::Bytes(_) | Self::MutableBytes(_))
    }
    fn as_bytes(&self) -> Option<BytesRef<'_>> {
        match self {
            Self::Bytes(bytes) => Some(BytesRef::Immutable(bytes)),
            Self::MutableBytes(bytes) => Some(BytesRef::Mutable(bytes.borrow())),
            _ => None,
        }
    }
    pub fn string(s: &str) -> Self {
        Self::String(s.into())
    }
    pub fn symbol(name: &str) -> Self {
        Self::Symbol(name.into())
    }
    /// A fresh identity on each construction; clones retain that identity.
    pub fn uninterned_symbol(name: &str) -> Self {
        Self::UninternedSymbol(name.into())
    }
    pub fn unreadable_symbol(name: &str) -> Self {
        Self::UnreadableSymbol(name.into())
    }
    pub fn keyword(name: &str) -> Self {
        Self::Keyword(name.into())
    }
    pub fn list(xs: Vec<Self>) -> Self {
        Self::List(Rc::new(xs))
    }
    pub fn function(arity: usize, captured: EnvId, code: Code) -> Self {
        Self::function_with_defaults(arity, arity, captured, code)
    }
    /// The compiled body supplies defaults for omitted trailing arguments.
    pub fn function_with_defaults(
        required: usize,
        arity: usize,
        captured: EnvId,
        code: Code,
    ) -> Self {
        Self::Function(Rc::new(Function {
            arity: Some(arity),
            required,
            captured,
            code,
        }))
    }
    /// A rest function has a minimum arity but no positional upper bound.
    pub fn function_with_rest(required: usize, captured: EnvId, code: Code) -> Self {
        Self::Function(Rc::new(Function {
            arity: None,
            required,
            captured,
            code,
        }))
    }
    pub fn module(env: EnvId, exports: Vec<String>) -> Self {
        Self::module_bindings(exports.into_iter().map(|name| (name, env)).collect())
    }
    /// Each export keeps the lexical environment at its source position.
    pub fn module_bindings(exports: Vec<(String, EnvId)>) -> Self {
        Self::Module(Rc::new(Module {
            exports: exports
                .into_iter()
                .map(|(name, env)| (name, Export::Binding(env)))
                .collect(),
        }))
    }
    // Reuse immutable export lookup internally; the frontend permits only
    // qualified native members, never bare namespace values.
    fn native_namespace(members: &[(&str, &'static str)]) -> Self {
        Self::native_namespace_with_constants(members, &[])
    }
    fn native_namespace_with_constants(
        members: &[(&str, &'static str)],
        constants: &[(&str, Value)],
    ) -> Self {
        Self::Module(Rc::new(Module {
            exports: members
                .iter()
                .map(|(member, function)| ((*member).to_owned(), Export::Native(function)))
                .chain(
                    constants
                        .iter()
                        .map(|(name, value)| ((*name).to_owned(), Export::Constant(value.clone()))),
                )
                .collect(),
        }))
    }
    pub fn truthy(&self) -> bool {
        !matches!(self, Self::Bool(false))
    }
    pub fn equals(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => a.equals(b),
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::String(a), Self::String(b)) => a == b,
            (Self::Bytes(a), Self::Bytes(b)) => a == b,
            (Self::MutableBytes(a), Self::MutableBytes(b)) => {
                // The public runtime shares the unique zero-length mutable
                // byte value. Its contents can never be changed by a write.
                Rc::ptr_eq(a, b) || (a.borrow().is_empty() && b.borrow().is_empty())
            }
            (Self::Char(a), Self::Char(b)) => a == b,
            (Self::Symbol(a), Self::Symbol(b))
            | (Self::UnreadableSymbol(a), Self::UnreadableSymbol(b))
            | (Self::Keyword(a), Self::Keyword(b)) => a == b,
            (Self::UninternedSymbol(a), Self::UninternedSymbol(b)) => Rc::ptr_eq(a, b),
            (Self::List(a), Self::List(b)) => {
                a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| a.equals(b))
            }
            (Self::Box(a), Self::Box(b)) => {
                Rc::ptr_eq(a, b)
                    || (!a.mutable
                        && !b.mutable
                        && a.contents.borrow().equals(&b.contents.borrow()))
            }
            (Self::Range(a), Self::Range(b)) => a == b,
            (Self::RangeSequence(a), Self::RangeSequence(b)) => Rc::ptr_eq(a, b),
            (Self::StringSequence(a), Self::StringSequence(b)) => Rc::ptr_eq(a, b),
            (Self::ListSequence(a), Self::ListSequence(b)) => Rc::ptr_eq(a, b),
            (Self::BytesSequence(a), Self::BytesSequence(b)) => Rc::ptr_eq(a, b),
            (Self::Function(a), Self::Function(b)) => Rc::ptr_eq(a, b),
            (Self::Composed(a), Self::Composed(b)) => Rc::ptr_eq(a, b),
            (Self::Module(a), Self::Module(b)) => Rc::ptr_eq(a, b),
            (Self::Builtin(a), Self::Builtin(b)) => a == b,
            (Self::Void, Self::Void) => true,
            _ => false,
        }
    }
    fn positional_arity(&self) -> Option<(usize, Option<usize>)> {
        match self {
            Self::Function(f) => Some((f.required, f.arity)),
            Self::Composed(f) => Some((f.required, f.arity)),
            Self::Builtin(name) => match *name {
                "print"
                | "println"
                | "List"
                | "List.append"
                | "Function.pass"
                | "Function.count"
                | "math.sum"
                | "math.product"
                | "math.gcd"
                | "math.lcm"
                | "String.append"
                | "Range.encloses"
                | "math.equal"
                | "math.less"
                | "math.less_or_equal"
                | "math.greater"
                | "math.greater_or_equal" => Some((0, None)),
                "to_string"
                | "Box"
                | "List.iota"
                | "List.to_list"
                | "List.length"
                | "List.reverse"
                | "List.to_sequence"
                | "List.first"
                | "List.last"
                | "List.rest"
                | "List.filter"
                | "Box.copy"
                | "Box.snapshot"
                | "error"
                | "Function.black_box"
                | "bits.length"
                | "Char.from_int"
                | "Char.to_int"
                | "Char.utf8_length"
                | "Char.is_alphabetic"
                | "Char.is_lowercase"
                | "Char.is_uppercase"
                | "Char.is_numeric"
                | "Char.is_whitespace"
                | "Char.is_blank"
                | "Char.is_iso_control"
                | "Char.is_titlecase"
                | "Char.is_symbolic"
                | "Char.is_punctuation"
                | "Char.is_graphic"
                | "Char.general_category"
                | "Char.is_extended_pictographic"
                | "Char.grapheme_break_property"
                | "Char.foldcase"
                | "Char.upcase"
                | "Char.downcase"
                | "Char.titlecase"
                | "Range.from"
                | "String.from_int"
                | "String.from_number"
                | "String.to_string"
                | "String.snapshot"
                | "String.from_list"
                | "Bytes.length"
                | "Bytes.copy"
                | "Bytes.from_list"
                | "Bytes.snapshot"
                | "Bytes.to_list"
                | "Bytes.to_sequence"
                | "String.length"
                | "String.to_list"
                | "String.to_sequence"
                | "String.upcase"
                | "String.downcase"
                | "String.foldcase"
                | "String.normalize_nfc"
                | "String.normalize_nfd"
                | "String.normalize_nfkc"
                | "String.normalize_nfkd"
                | "math.abs"
                | "math.real_part"
                | "math.imag_part"
                | "math.magnitude"
                | "math.angle"
                | "math.sqrt"
                | "math.exp"
                | "math.asin"
                | "math.acos"
                | "math.sin"
                | "math.cos"
                | "math.tan"
                | "math.floor"
                | "math.ceiling"
                | "math.round"
                | "math.truncate"
                | "math.exact"
                | "math.inexact"
                | "math.numerator"
                | "math.denominator"
                | "Symbol.from_string"
                | "Symbol.uninterned_from_string"
                | "Symbol.unreadable_from_string"
                | "Keyword.from_string"
                | "Keyword.from_symbol" => Some((1, Some(1))),
                "Bytes.get"
                | "List.cons"
                | "List.map"
                | "List.for_each"
                | "List.find"
                | "List.find_index"
                | "List.remove"
                | "List.get"
                | "List.add"
                | "List.delete"
                | "List.take"
                | "List.take_last"
                | "List.drop"
                | "List.drop_last"
                | "String.make"
                | "String.get"
                | "String.find"
                | "String.contains"
                | "String.starts_with"
                | "String.ends_with"
                | "math.expt"
                | "Range.is_connected"
                | "Range.from_to"
                | "Range.from_to_inclusive" => Some((2, Some(2))),
                "math.atan" | "math.log" | "Box.value" => Some((1, Some(2))),
                "List.contains" | "List.index" | "List.sublist" | "List.slice"
                | "String.substring" | "String.slice" => Some((2, Some(3))),
                "String.utf8_length" | "String.grapheme_count" | "String.grapheme_span" => {
                    Some((1, Some(3)))
                }
                "List.sort" | "String.join" | "String.split" | "String.trim" => Some((1, Some(2))),
                "List.set" | "List.insert" | "String.replace" | "bits.field" => Some((3, Some(3))),
                "math.min" | "math.max" | "Range.span" | "Range.intersect" => Some((1, None)),
                "Function.map" | "Function.for_each" => Some((2, None)),
                "Bytes.make" => Some((1, Some(2))),
                "Bytes.set" => Some((3, Some(3))),
                "Symbol.gen" => Some((0, Some(1))),
                "Bytes.utf8_string" | "Bytes.latin1_string" | "Bytes.utf8_length" => {
                    Some((1, Some(4)))
                }
                "Bytes.utf8_ref" | "Bytes.utf8_index" => Some((2, Some(5))),
                _ => None,
            },
            _ => None,
        }
    }
    // Positional metadata and this static slice survive without consulting the
    // composition arena. Compositions inherit the pre-function's keyword set.
    fn keyword_parameters(&self) -> &'static [&'static str] {
        match self {
            Self::Composed(function) => function.keywords,
            Self::Builtin("String.from_int") => &["radix"],
            Self::Builtin("String.join") => &["before_last"],
            Self::Builtin("String.replace") => &["all"],
            Self::Builtin("String.trim") => &["start", "end", "repeat"],
            Self::Builtin("String.split") => &["trim", "repeat"],
            Self::Builtin("List.filter") => &["keep", "skip"],
            _ => &[],
        }
    }
    // Callback contracts are checked even when no element is visited.
    fn callback_arity(&self, count: usize) -> Result<()> {
        let accepts = self.positional_arity().is_some_and(|(required, maximum)| {
            required <= count && maximum.is_none_or(|maximum| count <= maximum)
        });
        if accepts {
            Ok(())
        } else {
            Err(Error::new(format!(
                "expected a function accepting {count} {}",
                if count == 1 { "argument" } else { "arguments" }
            )))
        }
    }
    fn as_number(&self) -> Result<&Number> {
        if let Self::Number(n) = self {
            Ok(n)
        } else {
            Err(Error::new("expected a number"))
        }
    }
    fn index(&self) -> Result<usize> {
        self.as_number()?.index()
    }
    fn as_string(&self) -> Result<&str> {
        if let Self::String(s) = self {
            Ok(s)
        } else {
            Err(Error::new("expected a string"))
        }
    }
    fn as_list(&self) -> Result<&Vec<Value>> {
        if let Self::List(l) = self {
            Ok(l)
        } else {
            Err(Error::new("expected a list"))
        }
    }
    fn repr(&self) -> String {
        match self {
            Self::String(s) => format!("{s:?}"),
            Self::Bytes(bytes) => bytes_repr(bytes),
            Self::MutableBytes(bytes) => format!("{}.copy()", bytes_repr(&bytes.borrow())),
            Self::Char(c) => format!("Char{:?}", c.to_string()),
            Self::Symbol(name) | Self::UninternedSymbol(name) | Self::UnreadableSymbol(name) => {
                quoted_name(name, false)
            }
            Self::Keyword(name) => quoted_name(name, true),
            _ => self.to_string(),
        }
    }
}

// Read views hold a borrow only for an operation, never across language calls.
enum BytesRef<'a> {
    Immutable(&'a [u8]),
    Mutable(Ref<'a, Vec<u8>>),
}
impl std::ops::Deref for BytesRef<'_> {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match self {
            Self::Immutable(bytes) => bytes,
            Self::Mutable(bytes) => bytes,
        }
    }
}

// Ordinary names use the native reader's quoted-token form. Other names use a
// valid escaped Racket-datum spelling for diagnostics; the full public printer's
// choice of escapes is outside the bounded reader/printer subset.
fn quoted_name(name: &str, keyword: bool) -> String {
    let prefix = if keyword { "#'~" } else { "#'" };
    let mut chars = name.chars();
    if chars.next().is_some_and(|c| c == '_' || c.is_alphabetic())
        && chars.all(|c| c == '_' || c.is_alphanumeric())
    {
        format!("{prefix}{name}")
    } else {
        let escaped = name.replace('\\', "\\\\").replace('|', "\\|");
        format!("{prefix}#{{|{escaped}|}}")
    }
}

// Match the public text printer: replace each malformed UTF-8 byte separately.
fn bytes_text(mut bytes: &[u8]) -> String {
    let mut text = String::new();
    while !bytes.is_empty() {
        match std::str::from_utf8(bytes) {
            Ok(valid) => {
                text.push_str(valid);
                break;
            }
            Err(error) => {
                let valid = error.valid_up_to();
                text.push_str(
                    std::str::from_utf8(&bytes[..valid]).expect("validated UTF-8 prefix"),
                );
                text.push('�');
                bytes = &bytes[valid + 1..];
            }
        }
    }
    text
}

fn bytes_repr(bytes: &[u8]) -> String {
    let mut text = String::from("#\"");
    for byte in bytes {
        match byte {
            b'"' => text.push_str("\\\""),
            b'\\' => text.push_str("\\\\"),
            b'\n' => text.push_str("\\n"),
            b'\r' => text.push_str("\\r"),
            b'\t' => text.push_str("\\t"),
            32..=126 => text.push(char::from(*byte)),
            _ => text.push_str(&format!("\\{byte:03o}")),
        }
    }
    text.push('"');
    text
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(n) => write!(f, "{n}"),
            Self::Range(range) => write!(f, "{range}"),
            Self::RangeSequence(_)
            | Self::StringSequence(_)
            | Self::ListSequence(_)
            | Self::BytesSequence(_) => {
                write!(f, "Sequence.make(...)")
            }
            // Opaque until the public graph/cycle-aware box printer is ported.
            Self::Box(_) => write!(f, "Box(...)"),
            Self::Bool(b) => write!(f, "{}", if *b { "#true" } else { "#false" }),
            Self::String(s) => write!(f, "{s}"),
            Self::Bytes(bytes) => write!(f, "{}", bytes_text(bytes)),
            Self::MutableBytes(bytes) => write!(f, "{}", bytes_text(&bytes.borrow())),
            Self::Char(c) => write!(f, "{c}"),
            Self::Symbol(name)
            | Self::UninternedSymbol(name)
            | Self::UnreadableSymbol(name)
            | Self::Keyword(name) => write!(f, "{name}"),
            Self::Void => write!(f, "#void"),
            Self::Function(_) | Self::Composed(_) => write!(f, "#<function>"),
            Self::Module(_) => write!(f, "#<module>"),
            Self::Builtin(name) => write!(f, "#<function:{name}>"),
            Self::List(xs) => {
                write!(f, "[")?;
                for (i, x) in xs.iter().enumerate() {
                    if i != 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", x.repr())?;
                }
                write!(f, "]")
            }
        }
    }
}

struct Binding {
    mutable: bool,
    value: Option<Value>,
}
struct Environment {
    parent: Option<EnvId>,
    bindings: HashMap<String, Binding>,
}

/// Environments are arena-owned for the duration of a process. This avoids
/// reference-counting cycles for recursive closures, but is not a tracing GC.
/// Dead environments are not reclaimed yet; see the compatibility roadmap.
pub struct Runtime<'a> {
    environments: Vec<Environment>,
    compositions: Vec<Composition>,
    modules: Vec<Value>,
    native_math: Value,
    native_bits: Value,
    native_char: Value,
    native_function: Value,
    native_range: Value,
    native_string: Value,
    native_bytes: Value,
    native_readable_string: Value,
    native_symbol: Value,
    native_keyword: Value,
    native_box: Value,
    native_list: Value,
    output: &'a mut dyn Write,
    call_depth: usize,
    next_symbol: num_bigint::BigUint,
}

impl<'a> Runtime<'a> {
    pub fn new(output: &'a mut dyn Write) -> Self {
        Self {
            environments: vec![],
            compositions: vec![],
            modules: vec![],
            native_list: Value::native_namespace_with_constants(
                &[
                    ("cons", "List.cons"),
                    ("iota", "List.iota"),
                    ("to_list", "List.to_list"),
                    ("map", "List.map"),
                    ("filter", "List.filter"),
                    ("for_each", "List.for_each"),
                    ("find", "List.find"),
                    ("find_index", "List.find_index"),
                    ("contains", "List.contains"),
                    ("index", "List.index"),
                    ("remove", "List.remove"),
                    ("sort", "List.sort"),
                    ("length", "List.length"),
                    ("get", "List.get"),
                    ("set", "List.set"),
                    ("add", "List.add"),
                    ("insert", "List.insert"),
                    ("delete", "List.delete"),
                    ("append", "List.append"),
                    ("reverse", "List.reverse"),
                    ("take", "List.take"),
                    ("take_last", "List.take_last"),
                    ("drop", "List.drop"),
                    ("drop_last", "List.drop_last"),
                    ("sublist", "List.sublist"),
                    ("slice", "List.slice"),
                    ("to_sequence", "List.to_sequence"),
                    ("first", "List.first"),
                    ("last", "List.last"),
                    ("rest", "List.rest"),
                ],
                &[("empty", Value::list(vec![]))],
            ),
            native_box: Value::native_namespace(&[
                ("value", "Box.value"),
                ("copy", "Box.copy"),
                ("snapshot", "Box.snapshot"),
            ]),
            native_bits: Value::native_namespace(&[
                ("length", "bits.length"),
                ("field", "bits.field"),
            ]),
            native_math: Value::native_namespace_with_constants(
                &[
                    ("sum", "math.sum"),
                    ("product", "math.product"),
                    ("min", "math.min"),
                    ("max", "math.max"),
                    ("abs", "math.abs"),
                    ("sqrt", "math.sqrt"),
                    ("real_part", "math.real_part"),
                    ("imag_part", "math.imag_part"),
                    ("magnitude", "math.magnitude"),
                    ("angle", "math.angle"),
                    ("exp", "math.exp"),
                    ("log", "math.log"),
                    ("sin", "math.sin"),
                    ("asin", "math.asin"),
                    ("acos", "math.acos"),
                    ("atan", "math.atan"),
                    ("cos", "math.cos"),
                    ("tan", "math.tan"),
                    ("floor", "math.floor"),
                    ("ceiling", "math.ceiling"),
                    ("round", "math.round"),
                    ("truncate", "math.truncate"),
                    ("exact", "math.exact"),
                    ("inexact", "math.inexact"),
                    ("numerator", "math.numerator"),
                    ("denominator", "math.denominator"),
                    ("gcd", "math.gcd"),
                    ("lcm", "math.lcm"),
                    ("expt", "math.expt"),
                    ("equal", "math.equal"),
                    ("less", "math.less"),
                    ("less_or_equal", "math.less_or_equal"),
                    ("greater", "math.greater"),
                    ("greater_or_equal", "math.greater_or_equal"),
                ],
                &[("pi", Value::Number(Number::Inexact(std::f64::consts::PI)))],
            ),
            native_symbol: Value::native_namespace(&[
                ("from_string", "Symbol.from_string"),
                ("gen", "Symbol.gen"),
                ("uninterned_from_string", "Symbol.uninterned_from_string"),
                ("unreadable_from_string", "Symbol.unreadable_from_string"),
            ]),
            native_keyword: Value::native_namespace(&[
                ("from_string", "Keyword.from_string"),
                ("from_symbol", "Keyword.from_symbol"),
            ]),
            native_char: Value::native_namespace(&[
                ("from_int", "Char.from_int"),
                ("to_int", "Char.to_int"),
                ("utf8_length", "Char.utf8_length"),
                ("is_alphabetic", "Char.is_alphabetic"),
                ("is_lowercase", "Char.is_lowercase"),
                ("is_uppercase", "Char.is_uppercase"),
                ("is_numeric", "Char.is_numeric"),
                ("is_whitespace", "Char.is_whitespace"),
                ("is_blank", "Char.is_blank"),
                ("is_iso_control", "Char.is_iso_control"),
                ("is_titlecase", "Char.is_titlecase"),
                ("is_symbolic", "Char.is_symbolic"),
                ("is_punctuation", "Char.is_punctuation"),
                ("is_graphic", "Char.is_graphic"),
                ("general_category", "Char.general_category"),
                ("is_extended_pictographic", "Char.is_extended_pictographic"),
                ("grapheme_break_property", "Char.grapheme_break_property"),
                ("foldcase", "Char.foldcase"),
                ("upcase", "Char.upcase"),
                ("downcase", "Char.downcase"),
                ("titlecase", "Char.titlecase"),
            ]),
            native_range: Value::native_namespace(&[
                ("from", "Range.from"),
                ("from_to", "Range.from_to"),
                ("from_to_inclusive", "Range.from_to_inclusive"),
                ("encloses", "Range.encloses"),
                ("span", "Range.span"),
                ("intersect", "Range.intersect"),
                ("is_connected", "Range.is_connected"),
            ]),
            native_readable_string: Value::native_namespace(&[("to_string", "String.to_string")]),
            native_bytes: Value::native_namespace(&[
                ("make", "Bytes.make"),
                ("from_list", "Bytes.from_list"),
                ("copy", "Bytes.copy"),
                ("set", "Bytes.set"),
                ("length", "Bytes.length"),
                ("get", "Bytes.get"),
                ("snapshot", "Bytes.snapshot"),
                ("to_list", "Bytes.to_list"),
                ("to_sequence", "Bytes.to_sequence"),
                ("utf8_string", "Bytes.utf8_string"),
                ("latin1_string", "Bytes.latin1_string"),
                ("utf8_length", "Bytes.utf8_length"),
                ("utf8_ref", "Bytes.utf8_ref"),
                ("utf8_index", "Bytes.utf8_index"),
            ]),
            native_string: Value::native_namespace(&[
                ("make", "String.make"),
                ("from_list", "String.from_list"),
                ("from_int", "String.from_int"),
                ("from_number", "String.from_number"),
                ("to_string", "String.to_string"),
                ("snapshot", "String.snapshot"),
                ("join", "String.join"),
                ("replace", "String.replace"),
                ("split", "String.split"),
                ("trim", "String.trim"),
                ("length", "String.length"),
                ("get", "String.get"),
                ("append", "String.append"),
                ("upcase", "String.upcase"),
                ("downcase", "String.downcase"),
                ("foldcase", "String.foldcase"),
                ("normalize_nfc", "String.normalize_nfc"),
                ("normalize_nfd", "String.normalize_nfd"),
                ("normalize_nfkc", "String.normalize_nfkc"),
                ("normalize_nfkd", "String.normalize_nfkd"),
                ("substring", "String.substring"),
                ("slice", "String.slice"),
                ("find", "String.find"),
                ("contains", "String.contains"),
                ("starts_with", "String.starts_with"),
                ("ends_with", "String.ends_with"),
                ("utf8_length", "String.utf8_length"),
                ("grapheme_count", "String.grapheme_count"),
                ("grapheme_span", "String.grapheme_span"),
                ("to_list", "String.to_list"),
                ("to_sequence", "String.to_sequence"),
            ]),
            native_function: Value::native_namespace(&[
                ("map", "Function.map"),
                ("for_each", "Function.for_each"),
                ("pass", "Function.pass"),
                ("count", "Function.count"),
                ("black_box", "Function.black_box"),
            ]),
            output,
            call_depth: 0,
            next_symbol: num_bigint::BigUint::default(),
        }
    }
    pub fn install_module(&mut self, module: Value) {
        self.modules.push(module);
    }
    pub fn module(&self, id: usize) -> Result<Value> {
        self.modules
            .get(id)
            .cloned()
            .ok_or_else(|| Error::new("module dependency is not initialized"))
    }
    /// Only a syntactic member prefix uses this lookup. Bare/aliased Box
    /// and List values still use get() and remain constructor callbacks.
    pub fn get_member_prefix(&self, env: EnvId, name: &str, site: Site) -> Result<Value> {
        if self.find(env, name).is_none() {
            match name {
                "Box" => return Ok(self.native_box.clone()),
                "List" => return Ok(self.native_list.clone()),
                _ => {}
            }
        }
        self.get(env, name, site)
    }
    /// Resolve an exported call target; generated lowering chooses its order
    /// relative to argument evaluation. Other receivers use the method path.
    pub fn module_member(&self, receiver: &Value, name: &str, site: Site) -> Result<Option<Value>> {
        if matches!(receiver, Value::Module(_)) {
            self.member(receiver.clone(), name, site).map(Some)
        } else {
            Ok(None)
        }
    }
    /// Resolve module exports or list-property call targets before ordinary
    /// arguments, or after arguments for general-splice calls. A property can
    /// contain any value; call dispatch diagnoses non-functions afterwards.
    pub fn call_member(&self, receiver: &Value, name: &str, site: Site) -> Result<Option<Value>> {
        if matches!(name, "first" | "last" | "rest" | "value") {
            self.member(receiver.clone(), name, site).map(Some)
        } else {
            self.module_member(receiver, name, site)
        }
    }
    pub fn member(&self, receiver: Value, name: &str, site: Site) -> Result<Value> {
        if name == "value" && !matches!(receiver, Value::Module(_)) {
            let Value::Box(cell) = receiver else {
                return Err(Error::new("box property expected a box").at(site));
            };
            let value = cell.contents.borrow().clone();
            return Ok(value);
        }
        if matches!(name, "first" | "last" | "rest") && !matches!(receiver, Value::Module(_)) {
            return (|| {
                let Value::List(values) = receiver else {
                    return Err(Error::new("list property expected a nonempty list"));
                };
                if values.is_empty() {
                    return Err(Error::new("list property expected a nonempty list"));
                }
                Ok(match name {
                    "first" => values[0].clone(),
                    "last" => values[values.len() - 1].clone(),
                    _ => Value::list(values[1..].to_vec()),
                })
            })()
            .map_err(|error| error.at(site));
        }
        let Value::Module(module) = receiver else {
            return Err(Error::new("expected an imported module prefix").at(site));
        };
        let export = module
            .exports
            .get(name)
            .ok_or_else(|| Error::new(format!("module does not export {name}")).at(site))?;
        match export {
            Export::Binding(env) => self.get(*env, name, site),
            Export::Native(function) => Ok(Value::Builtin(function)),
            Export::Constant(value) => Ok(value.clone()),
        }
    }
    /// A module prints each non-void expression result in expression mode.
    pub fn display_result(&mut self, value: Value, site: Site) -> Result<()> {
        if !matches!(value, Value::Void) {
            writeln!(self.output, "{}", value.repr()).map_err(|e| io_error(e).at(site))?;
        }
        Ok(())
    }
    pub fn scope(&mut self, parent: Option<EnvId>) -> EnvId {
        let id = self.environments.len();
        self.environments.push(Environment {
            parent,
            bindings: HashMap::new(),
        });
        id
    }
    pub fn declare(&mut self, env: EnvId, name: &str, mutable: bool) {
        self.environments[env].bindings.insert(
            name.into(),
            Binding {
                mutable,
                value: None,
            },
        );
    }
    pub fn initialize(&mut self, env: EnvId, name: &str, value: Value) {
        self.environments[env]
            .bindings
            .get_mut(name)
            .expect("resolved declaration")
            .value = Some(value);
    }
    pub fn bind(&mut self, env: EnvId, name: &str, value: Value) {
        self.declare(env, name, false);
        self.initialize(env, name, value);
    }
    fn find(&self, mut env: EnvId, name: &str) -> Option<EnvId> {
        loop {
            if self.environments[env].bindings.contains_key(name) {
                return Some(env);
            }
            env = self.environments[env].parent?;
        }
    }
    pub fn get(&self, env: EnvId, name: &str, site: Site) -> Result<Value> {
        if let Some(id) = self.find(env, name) {
            return self.environments[id].bindings[name]
                .value
                .clone()
                .ok_or_else(|| Error::new(format!("{name} used before initialization")).at(site));
        }
        match name {
            "math" => Ok(self.native_math.clone()),
            "bits" => Ok(self.native_bits.clone()),
            "Char" => Ok(self.native_char.clone()),
            "Function" => Ok(self.native_function.clone()),
            "Range" => Ok(self.native_range.clone()),
            "String" => Ok(self.native_string.clone()),
            "Bytes" => Ok(self.native_bytes.clone()),
            "ReadableString" => Ok(self.native_readable_string.clone()),
            "Symbol" => Ok(self.native_symbol.clone()),
            "Keyword" => Ok(self.native_keyword.clone()),
            "print" => Ok(Value::Builtin("print")),
            "println" => Ok(Value::Builtin("println")),
            "to_string" => Ok(Value::Builtin("to_string")),
            "List" => Ok(Value::Builtin("List")),
            "Box" => Ok(Value::Builtin("Box")),
            "error" => Ok(Value::Builtin("error")),
            _ => Err(Error::new(format!("unbound identifier {name}")).at(site)),
        }
    }
    pub fn assign(&mut self, env: EnvId, name: &str, value: Value, site: Site) -> Result<()> {
        let id = self
            .find(env, name)
            .ok_or_else(|| Error::new(format!("unbound identifier {name}")).at(site))?;
        let binding = self.environments[id].bindings.get_mut(name).unwrap();
        if !binding.mutable {
            return Err(Error::new(format!("immutable binding {name}")).at(site));
        }
        if binding.value.is_none() {
            return Err(Error::new(format!("{name} assigned before initialization")).at(site));
        }
        binding.value = Some(value);
        Ok(())
    }
    /// The receiver and replacement are evaluated before this operation, and
    /// no RefCell borrow survives a Rhombus call or value clone.
    pub fn assign_box(&mut self, receiver: Value, value: Value, site: Site) -> Result<()> {
        let Value::Box(cell) = receiver else {
            return Err(Error::new("box property assignment expected a mutable box").at(site));
        };
        if !cell.mutable {
            return Err(Error::new("cannot assign to an immutable box").at(site));
        }
        *cell.contents.borrow_mut() = value;
        Ok(())
    }
    pub fn compose(&mut self, post: Value, pre: Value, site: Site) -> Result<Value> {
        if post.positional_arity().is_none() {
            return Err(Error::new("compose expected a post function").at(site));
        }
        let (required, arity) = pre
            .positional_arity()
            .ok_or_else(|| Error::new("compose expected a pre function").at(site))?;
        post.callback_arity(1).map_err(|error| error.at(site))?;
        let index = self.compositions.len();
        let keywords = pre.keyword_parameters();
        self.compositions.push(Composition { post, pre });
        Ok(Value::Composed(Rc::new(ComposedFunction {
            index,
            required,
            arity,
            keywords,
        })))
    }
    pub fn call(&mut self, function: Value, args: Vec<Value>, site: Site) -> Result<Value> {
        self.call_keywords(function, args, Vec::new(), site)
    }
    /// Call with separately carried keyword values. Compiled user functions
    /// currently accept positional parameters only; composition forwards named
    /// values to its pre-function and clears them before its post-function.
    pub fn call_keywords(
        &mut self,
        function: Value,
        args: Vec<Value>,
        keywords: KeywordArgs,
        site: Site,
    ) -> Result<Value> {
        if self.call_depth >= 256 {
            return Err(Error::new("native non-tail call depth limit reached (256)").at(site));
        }
        self.call_depth += 1;
        let result = self.call_loop(function, args, keywords, site);
        self.call_depth -= 1;
        result
    }
    fn call_loop(
        &mut self,
        mut function: Value,
        mut args: Vec<Value>,
        mut keywords: KeywordArgs,
        mut site: Site,
    ) -> Result<Value> {
        let mut result_checks = Vec::new();
        loop {
            let mut seen = std::collections::HashSet::new();
            for (name, _) in &keywords {
                if !seen.insert(*name) {
                    return Err(Error::new(format!("duplicate keyword argument ~{name}")).at(site));
                }
            }
            let step = match function {
                Value::Function(f) => {
                    reject_keywords(&keywords).map_err(|e| e.at(site))?;
                    check_arity(&args, f.required, f.arity).map_err(|e| e.at(site))?;
                    (f.code)(self, f.captured, args).map_err(|e| e.at(site))?
                }
                Value::Composed(composed) => {
                    check_arity(&args, composed.required, composed.arity)
                        .map_err(|e| e.at(site))?;
                    let operands = self.compositions.get(composed.index).ok_or_else(|| {
                        Error::new("composition is not available in this runtime").at(site)
                    })?;
                    let (post, pre) = (operands.post.clone(), operands.pre.clone());
                    let value =
                        self.call_keywords(pre, args, std::mem::take(&mut keywords), site)?;
                    Step::TailCall {
                        function: post,
                        args: vec![value],
                        site,
                    }
                }
                Value::Builtin(name) => Step::Return(
                    if keywords.is_empty() {
                        self.builtin(name, args, site)
                    } else if name == "List.filter" {
                        arity(&args, 1).map_err(|e| e.at(site))?;
                        self.list_filter(
                            args[0].clone(),
                            Vec::new(),
                            std::mem::take(&mut keywords),
                            site,
                        )
                    } else if matches!(
                        name,
                        "String.from_int"
                            | "String.join"
                            | "String.replace"
                            | "String.trim"
                            | "String.split"
                    ) {
                        string::native_keywords(name, &args, &keywords)
                    } else {
                        reject_keywords(&keywords).and_then(|()| self.builtin(name, args, site))
                    }
                    .map_err(|e| e.at(site))?,
                ),
                _ => return Err(Error::new("value is not callable").at(site)),
            };
            match step {
                Step::KeywordTailCall {
                    function: next,
                    args: next_args,
                    keywords: next_keywords,
                    site: next_site,
                } => {
                    function = next;
                    args = next_args;
                    keywords = next_keywords;
                    site = next_site;
                }
                Step::CheckedKeywordTailCall {
                    function: next,
                    args: next_args,
                    keywords: next_keywords,
                    site: next_site,
                    checks,
                } => {
                    result_checks.extend(checks.into_iter().rev());
                    function = next;
                    args = next_args;
                    keywords = next_keywords;
                    site = next_site;
                }
                Step::Return(mut value) => {
                    while let Some((annotation, result_site)) = result_checks.pop() {
                        value = check_result_annotation(value, annotation, result_site)?;
                    }
                    return Ok(value);
                }
                Step::CheckedTailCall {
                    function: next,
                    args: next_args,
                    site: next_site,
                    checks,
                } => {
                    // Existing callers are outer; this transfer's inner
                    // predicates must be popped before those callers.
                    result_checks.extend(checks.into_iter().rev());
                    keywords.clear();
                    function = next;
                    args = next_args;
                    site = next_site;
                }
                Step::TailCall {
                    function: next,
                    args: next_args,
                    site: next_site,
                } => {
                    keywords.clear();
                    function = next;
                    args = next_args;
                    site = next_site;
                }
            }
        }
    }
    fn builtin(&mut self, name: &'static str, args: Vec<Value>, site: Site) -> Result<Value> {
        match name {
            "print" | "println" => {
                for (i, arg) in args.iter().enumerate() {
                    if i != 0 {
                        write!(self.output, " ").map_err(io_error)?;
                    }
                    if let Some(bytes) = arg.as_bytes() {
                        self.output.write_all(&bytes).map_err(io_error)?;
                    } else {
                        write!(self.output, "{arg}").map_err(io_error)?;
                    }
                }
                if name == "println" {
                    writeln!(self.output).map_err(io_error)?;
                }
                Ok(Value::Void)
            }
            "Bytes.make" | "Bytes.from_list" => bytes::construct(name, &args),
            "Bytes.length"
            | "Bytes.copy"
            | "Bytes.set"
            | "Bytes.get"
            | "Bytes.snapshot"
            | "Bytes.to_list"
            | "Bytes.to_sequence"
            | "Bytes.utf8_string"
            | "Bytes.latin1_string"
            | "Bytes.utf8_length"
            | "Bytes.utf8_ref"
            | "Bytes.utf8_index" => {
                if matches!(
                    name,
                    "Bytes.utf8_string" | "Bytes.latin1_string" | "Bytes.utf8_length"
                ) {
                    arity_range(&args, 1, 4)?;
                } else if matches!(name, "Bytes.utf8_ref" | "Bytes.utf8_index") {
                    arity_range(&args, 2, 5)?;
                } else {
                    arity(
                        &args,
                        match name {
                            "Bytes.get" => 2,
                            "Bytes.set" => 3,
                            _ => 1,
                        },
                    )?;
                }
                if !args[0].is_bytes() {
                    return Err(Error::new("Bytes operation expected a byte string"));
                }
                self.method(args[0].clone(), &name[6..], args[1..].to_vec(), site)
            }
            "to_string" => {
                arity(&args, 1)?;
                Ok(Value::string(&args[0].to_string()))
            }
            "List" => Ok(Value::list(args)),
            "List.cons" => {
                arity(&args, 2)?;
                args[1].as_list()?;
                self.method(
                    args[1].clone(),
                    "insert",
                    vec![Value::Number(Number::integer(0)), args[0].clone()],
                    site,
                )
            }
            "List.iota" => {
                arity(&args, 1)?;
                if !annotation_matches(&args[0], "Nat")? {
                    return Err(Error::new("List.iota expected a nonnegative exact integer"));
                }
                // Reuse exact-length validation and the eager range allocation
                // budget before reserving storage or enumerating any elements.
                let range = range::Range::new(&Value::Number(Number::integer(0)), &args[0], false)?;
                Ok(Value::list(range.to_list()?))
            }
            "List.filter" => {
                arity(&args, 1)?;
                self.list_filter(args[0].clone(), Vec::new(), Vec::new(), site)
            }
            "List.append" => self.method(Value::list(vec![]), "append", args, site),
            "List.map" | "List.for_each" | "List.find" | "List.find_index" | "List.contains"
            | "List.index" | "List.remove" | "List.sort" | "List.length" | "List.get"
            | "List.set" | "List.add" | "List.insert" | "List.delete" | "List.reverse"
            | "List.take" | "List.take_last" | "List.drop" | "List.drop_last" | "List.sublist"
            | "List.slice" | "List.to_list" | "List.to_sequence" => {
                // Check namespace arity before removing its explicit receiver.
                let (required, maximum) = Value::Builtin(name).positional_arity().unwrap();
                check_arity(&args, required, maximum)?;
                let mut args = args.into_iter();
                let receiver = args.next().unwrap();
                // Generic receiver dispatch also accepts strings/ranges/modules;
                // List namespace functions must enforce their list contract first.
                receiver.as_list()?;
                self.method(receiver, &name[5..], args.collect(), site)
            }
            "List.first" | "List.last" | "List.rest" => {
                arity(&args, 1)?;
                if !matches!(args[0], Value::List(_)) {
                    return Err(Error::new("list property expected a nonempty list"));
                }
                self.member(args.into_iter().next().unwrap(), &name[5..], site)
            }
            "Box" => {
                arity(&args, 1)?;
                Ok(Value::Box(BoxValue::new(
                    args.into_iter().next().unwrap(),
                    true,
                )))
            }
            "Box.value" => {
                arity_range(&args, 1, 2)?;
                if !matches!(args[0], Value::Box(_)) {
                    return Err(Error::new("Box.value expected a box"));
                }
                if args.len() == 1 {
                    self.member(args[0].clone(), "value", site)
                } else {
                    self.assign_box(args[0].clone(), args[1].clone(), site)?;
                    Ok(Value::Void)
                }
            }
            "Box.copy" | "Box.snapshot" => {
                arity(&args, 1)?;
                if !matches!(args[0], Value::Box(_)) {
                    return Err(Error::new("box copy/snapshot expected a box"));
                }
                self.method(args[0].clone(), &name[4..], vec![], site)
            }
            "Function.pass" => Ok(Value::Void),
            "Function.count" => Ok(Value::Number(Number::integer(args.len()))),
            "Function.black_box" => {
                arity(&args, 1)?;
                // Move the original value through Rust's best-effort optimizer
                // barrier, preserving shared storage and floating-point bits.
                Ok(std::hint::black_box(args.into_iter().next().unwrap()))
            }
            "bits.length" => {
                arity(&args, 1)?;
                args[0].as_number()?.bit_length().map(Value::Number)
            }
            "bits.field" => {
                arity(&args, 3)?;
                args[0]
                    .as_number()?
                    .bit_field(args[1].as_number()?, args[2].as_number()?)
                    .map(Value::Number)
            }
            "math.sum" | "math.product" => {
                let sum = name == "math.sum";
                let mut result = Number::integer(if sum { 0 } else { 1 });
                for arg in args {
                    result = result.binary(if sum { "+" } else { "*" }, arg.as_number()?)?;
                }
                Ok(Value::Number(result))
            }
            "math.min" | "math.max" => {
                check_arity(&args, 1, None)?;
                // Fold left to right, switching to floating comparison when
                // the first inexact argument is encountered. Converting all
                // arguments upfront changes underflow and signed-zero results.
                // Do not use f64::min/max: they ignore NaN.
                let compare = |a: &Number, b: &Number, inexact: bool| {
                    if inexact {
                        a.as_f64().partial_cmp(&b.as_f64())
                    } else {
                        a.compare(b)
                    }
                };
                let mut selected = args[0].as_number()?;
                let mut inexact = matches!(selected, Number::Inexact(_));
                let mut unordered = compare(selected, selected, inexact).is_none();
                let replace = if name == "math.min" {
                    std::cmp::Ordering::Greater
                } else {
                    std::cmp::Ordering::Less
                };
                for arg in &args[1..] {
                    // Validate every argument even after a NaN has been seen.
                    let value = arg.as_number()?;
                    inexact |= matches!(value, Number::Inexact(_));
                    match compare(selected, value, inexact) {
                        None => unordered = true,
                        Some(order) if order.is_eq() || order == replace => selected = value,
                        _ => {}
                    }
                }
                Ok(Value::Number(if unordered {
                    Number::Inexact(f64::NAN)
                } else if inexact {
                    Number::Inexact(selected.as_f64())
                } else {
                    selected.clone()
                }))
            }
            "math.real_part" | "math.imag_part" | "math.magnitude" | "math.angle" => {
                arity(&args, 1)?;
                let value = args[0].as_number()?;
                Ok(Value::Number(match name {
                    "math.real_part" => value.clone(),
                    "math.imag_part" => Number::integer(0),
                    "math.magnitude" => value.unary_math("abs")?,
                    "math.angle" => value.angle()?,
                    _ => unreachable!(),
                }))
            }
            "math.asin" | "math.acos" => {
                arity(&args, 1)?;
                args[0]
                    .as_number()?
                    .inverse_trigonometric(&name[5..])
                    .map(Value::Number)
            }
            "math.atan" => {
                arity_range(&args, 1, 2)?;
                let y = args[0].as_number()?;
                match args.get(1) {
                    Some(x) => y.arctangent2(x.as_number()?).map(Value::Number),
                    None => y.inverse_trigonometric("atan").map(Value::Number),
                }
            }
            "math.sin" | "math.cos" | "math.tan" => {
                arity(&args, 1)?;
                args[0]
                    .as_number()?
                    .trigonometric(&name[5..])
                    .map(Value::Number)
            }
            "math.log" => {
                arity_range(&args, 1, 2)?;
                let value = args[0].as_number()?;
                let base = args.get(1).map(Value::as_number).transpose()?;
                value.logarithm(base).map(Value::Number)
            }
            "math.exp" => {
                arity(&args, 1)?;
                Ok(Value::Number(args[0].as_number()?.exponential()))
            }
            "math.sqrt" => {
                arity(&args, 1)?;
                args[0].as_number()?.square_root().map(Value::Number)
            }
            "math.abs" | "math.floor" | "math.ceiling" | "math.round" | "math.truncate" => {
                arity(&args, 1)?;
                args[0]
                    .as_number()?
                    .unary_math(&name[5..])
                    .map(Value::Number)
            }
            "math.equal"
            | "math.less"
            | "math.less_or_equal"
            | "math.greater"
            | "math.greater_or_equal" => {
                use std::cmp::Ordering::{Equal, Greater, Less};
                let mut previous: Option<&Number> = None;
                let mut matched = true;
                for value in &args {
                    // Type-check every argument, including singleton calls and
                    // values following an earlier false or unordered pair.
                    let number = value.as_number()?;
                    if let Some(previous) = previous {
                        let order = previous.compare(number);
                        matched &= match name {
                            "math.equal" => order == Some(Equal),
                            "math.less" => order == Some(Less),
                            "math.less_or_equal" => matches!(order, Some(Less | Equal)),
                            "math.greater" => order == Some(Greater),
                            _ => matches!(order, Some(Greater | Equal)),
                        };
                    }
                    previous = Some(number);
                }
                Ok(Value::Bool(matched))
            }
            "math.expt" => {
                arity(&args, 2)?;
                args[0]
                    .as_number()?
                    .binary("**", args[1].as_number()?)
                    .map(Value::Number)
            }
            "math.gcd" | "math.lcm" => {
                Number::rational_divisor(args.iter().map(Value::as_number), name == "math.lcm")
                    .map(Value::Number)
            }
            "math.numerator" | "math.denominator" => {
                arity(&args, 1)?;
                args[0]
                    .as_number()?
                    .rational_component(name == "math.numerator")
                    .map(Value::Number)
            }
            "math.exact" | "math.inexact" => {
                arity(&args, 1)?;
                let number = args[0].as_number()?;
                Ok(Value::Number(if name == "math.exact" {
                    number.to_exact()?
                } else {
                    Number::Inexact(number.as_f64())
                }))
            }
            "Symbol.gen" => {
                arity_range(&args, 0, 1)?;
                let stem = match args.first() {
                    None => "g",
                    Some(
                        Value::String(name)
                        | Value::Symbol(name)
                        | Value::UninternedSymbol(name)
                        | Value::UnreadableSymbol(name),
                    ) => name,
                    _ => return Err(Error::new("Symbol.gen expected a string or symbol")),
                };
                // The label is a debugging aid, not the source of identity.
                // BigUint avoids counter overflow; separate Runtime instances
                // can reuse labels while retaining distinct Rc identities.
                let label = format!("{stem}{}", self.next_symbol);
                self.next_symbol += 1u8;
                Ok(Value::uninterned_symbol(&label))
            }
            "Symbol.uninterned_from_string" | "Symbol.unreadable_from_string" => {
                arity(&args, 1)?;
                let text = args[0].as_string()?;
                Ok(if name == "Symbol.uninterned_from_string" {
                    Value::uninterned_symbol(text)
                } else {
                    Value::unreadable_symbol(text)
                })
            }
            "Symbol.from_string" | "Keyword.from_string" => {
                arity(&args, 1)?;
                let name_value = args[0].as_string()?;
                Ok(if name == "Symbol.from_string" {
                    Value::symbol(name_value)
                } else {
                    Value::keyword(name_value)
                })
            }
            "Keyword.from_symbol" => {
                arity(&args, 1)?;
                let (Value::Symbol(name)
                | Value::UninternedSymbol(name)
                | Value::UnreadableSymbol(name)) = &args[0]
                else {
                    return Err(Error::new("expected a symbol"));
                };
                Ok(Value::Keyword(name.clone()))
            }
            "Range.encloses" | "Range.is_connected" | "Range.span" | "Range.intersect" => {
                range::native(name, &args)
            }
            "Range.from_to" | "Range.from_to_inclusive" => {
                arity(&args, 2)?;
                range::Range::new(&args[0], &args[1], name == "Range.from_to_inclusive")
                    .map(|range| Value::Range(Rc::new(range)))
            }
            "Range.from" => {
                arity(&args, 1)?;
                range::Range::from_start(&args[0]).map(|range| Value::Range(Rc::new(range)))
            }
            "String.make"
            | "String.from_int"
            | "String.from_number"
            | "String.to_string"
            | "String.snapshot"
            | "String.from_list"
            | "String.join"
            | "String.replace"
            | "String.split"
            | "String.trim"
            | "String.length"
            | "String.get"
            | "String.append"
            | "String.substring"
            | "String.slice"
            | "String.find"
            | "String.contains"
            | "String.starts_with"
            | "String.ends_with"
            | "String.grapheme_count"
            | "String.grapheme_span"
            | "String.utf8_length"
            | "String.to_list"
            | "String.to_sequence"
            | "String.upcase"
            | "String.downcase"
            | "String.foldcase"
            | "String.normalize_nfc"
            | "String.normalize_nfd"
            | "String.normalize_nfkc"
            | "String.normalize_nfkd" => string::native(name, &args),
            "Char.to_int"
            | "Char.utf8_length"
            | "Char.is_alphabetic"
            | "Char.is_lowercase"
            | "Char.is_uppercase"
            | "Char.is_numeric"
            | "Char.is_whitespace"
            | "Char.is_blank"
            | "Char.is_iso_control"
            | "Char.is_titlecase"
            | "Char.is_symbolic"
            | "Char.is_punctuation"
            | "Char.is_graphic"
            | "Char.general_category"
            | "Char.is_extended_pictographic"
            | "Char.grapheme_break_property"
            | "Char.foldcase"
            | "Char.upcase"
            | "Char.downcase"
            | "Char.titlecase" => character::native(name, &args),
            "Char.from_int" => {
                arity(&args, 1)?;
                let scalar = args[0].as_number()?.index().ok()
                    .and_then(|n| u32::try_from(n).ok()).and_then(char::from_u32)
                    .ok_or_else(|| Error::new("Char.from_int expected an exact Unicode scalar value (0..=0x10FFFF excluding 0xD800..=0xDFFF)"))?;
                Ok(Value::Char(scalar))
            }
            "Function.map" | "Function.for_each" => {
                check_arity(&args, 2, None)?;
                let mut args = args.into_iter();
                let function = args.next().unwrap();
                self.function_iteration(function, args.collect(), name == "Function.map", site)
            }
            "error" => {
                arity(&args, 1)?;
                Err(Error::new(args[0].to_string()))
            }
            _ => unreachable!(),
        }
    }
    fn function_iteration(
        &mut self,
        function: Value,
        args: Vec<Value>,
        collect: bool,
        site: Site,
    ) -> Result<Value> {
        if function.positional_arity().is_none() {
            return Err(Error::new("expected a function"));
        }
        check_arity(&args, 1, None)?;
        let lists = args
            .iter()
            .map(Value::as_list)
            .collect::<Result<Vec<_>>>()?;
        let length = lists[0].len();
        if lists.iter().any(|list| list.len() != length) {
            return Err(Error::new(
                "function iteration requires lists with the same length",
            ));
        }
        function.callback_arity(lists.len())?;
        let mut results = if collect {
            Vec::with_capacity(length)
        } else {
            Vec::new()
        };
        for index in 0..length {
            let values = lists.iter().map(|list| list[index].clone()).collect();
            let result = self.call(function.clone(), values, site)?;
            if collect {
                results.push(result);
            }
        }
        Ok(if collect {
            Value::list(results)
        } else {
            Value::Void
        })
    }
    fn list_filter(
        &mut self,
        receiver: Value,
        args: Vec<Value>,
        keywords: KeywordArgs,
        site: Site,
    ) -> Result<Value> {
        arity(&args, 0)?;
        let values = receiver.as_list()?;
        let (mut keep, mut skip) = (None, None);
        for (name, predicate) in keywords {
            let target = match name {
                "keep" => &mut keep,
                "skip" => &mut skip,
                _ => {
                    return Err(Error::new(format!(
                        "List.filter does not accept keyword ~{name}"
                    )))
                }
            };
            if target.is_some() {
                return Err(Error::new(format!("duplicate keyword argument ~{name}")));
            }
            *target = Some(predicate);
        }
        // Validate both optional predicates before visiting any element, including
        // for empty input. Defaults need no callback invocation or allocation.
        for predicate in [&keep, &skip].into_iter().flatten() {
            predicate.callback_arity(1)?;
        }
        let mut result = Vec::new();
        for value in values {
            if let Some(predicate) = &keep {
                if !self
                    .call(predicate.clone(), vec![value.clone()], site)?
                    .truthy()
                {
                    continue;
                }
            }
            if let Some(predicate) = &skip {
                if self
                    .call(predicate.clone(), vec![value.clone()], site)?
                    .truthy()
                {
                    continue;
                }
            }
            result.push(value.clone());
        }
        Ok(Value::list(result))
    }
    pub fn method_keywords(
        &mut self,
        receiver: Value,
        name: &str,
        args: Vec<Value>,
        keywords: KeywordArgs,
        site: Site,
    ) -> Result<Value> {
        if let Some(function) = self.call_member(&receiver, name, site)? {
            return self.call_keywords(function, args, keywords, site);
        }
        if name == "filter" {
            return self
                .list_filter(receiver, args, keywords, site)
                .map_err(|e| e.at(site));
        }
        if matches!(name, "replace" | "trim" | "split") {
            let mut seen = std::collections::HashSet::new();
            for (name, _) in &keywords {
                if !seen.insert(*name) {
                    return Err(Error::new(format!("duplicate keyword argument ~{name}")).at(site));
                }
            }
            return match name {
                "replace" => string::replace_keywords(&receiver, &args, &keywords),
                "trim" => string::trim_keywords(&receiver, &args, &keywords),
                "split" => string::split_keywords(&receiver, &args, &keywords),
                _ => unreachable!(),
            }
            .map_err(|e| e.at(site));
        }
        reject_keywords(&keywords).map_err(|e| e.at(site))?;
        self.method(receiver, name, args, site)
    }
    pub fn method(
        &mut self,
        receiver: Value,
        name: &str,
        args: Vec<Value>,
        site: Site,
    ) -> Result<Value> {
        self.method_inner(receiver, name, args, site)
            .map_err(|e| e.at(site))
    }
    fn method_inner(
        &mut self,
        receiver: Value,
        name: &str,
        args: Vec<Value>,
        site: Site,
    ) -> Result<Value> {
        if matches!(receiver, Value::Module(_)) || matches!(name, "first" | "last" | "rest") {
            let function = self.member(receiver, name, site)?;
            return self.call(function, args, site);
        }
        if let Some(result) = bytes::method(&receiver, name, &args) {
            return result;
        }
        if name == "copy" || (name == "snapshot" && !matches!(receiver, Value::String(_))) {
            arity(&args, 0)?;
            let Value::Box(cell) = receiver else {
                return Err(Error::new("box copy/snapshot expected a box"));
            };
            if name == "snapshot" && !cell.mutable {
                return Ok(Value::Box(cell));
            }
            let contents = cell.contents.borrow().clone();
            return Ok(Value::Box(BoxValue::new(contents, name == "copy")));
        }
        if receiver.positional_arity().is_some() && matches!(name, "map" | "for_each") {
            return self.function_iteration(receiver, args, name == "map", site);
        }
        if let Some(result) = range::operation_method(&receiver, name, &args) {
            return result;
        }
        if let Value::Range(range) = &receiver {
            if let Some(result) = range::method(range, name, &args) {
                return result;
            }
        }
        if let Some(result) = character::method(&receiver, name, &args) {
            return result;
        }
        if let Some(result) = string::method(&receiver, name, &args) {
            return result;
        }
        if name == "filter" {
            return self.list_filter(receiver, args, Vec::new(), site);
        }
        match name {
            "to_list" => {
                arity(&args, 0)?;
                receiver.as_list()?;
                Ok(receiver)
            }
            "to_sequence" => {
                arity(&args, 0)?;
                let Value::List(values) = receiver else {
                    return Err(Error::new("to_sequence expects a list, string or range"));
                };
                Ok(range::list_sequence(values))
            }
            "length" => {
                arity(&args, 0)?;
                let n = match receiver {
                    Value::List(xs) => xs.len(),
                    Value::Bytes(bytes) => bytes.len(),
                    Value::MutableBytes(bytes) => bytes.borrow().len(),
                    _ => return Err(Error::new("length expects a string or list")),
                };
                Ok(Value::Number(Number::integer(n)))
            }
            "to_string" => {
                arity(&args, 0)?;
                Ok(Value::string(&receiver.to_string()))
            }
            "get" => {
                arity(&args, 1)?;
                index(receiver, args[0].clone(), site)
            }
            "set" => {
                arity(&args, 2)?;
                let mut xs = receiver.as_list()?.clone();
                let n = args[0].index()?;
                let slot = xs
                    .get_mut(n)
                    .ok_or_else(|| Error::new("list index out of range"))?;
                *slot = args[1].clone();
                Ok(Value::list(xs))
            }
            "add" => {
                arity(&args, 1)?;
                let mut xs = receiver.as_list()?.clone();
                xs.push(args[0].clone());
                Ok(Value::list(xs))
            }
            "reverse" => {
                arity(&args, 0)?;
                let mut xs = receiver.as_list()?.clone();
                xs.reverse();
                Ok(Value::list(xs))
            }
            "insert" => {
                arity(&args, 2)?;
                let xs = receiver.as_list()?;
                let n = args[0].index()?;
                if n > xs.len() {
                    return Err(Error::new("list insertion index out of range"));
                }
                let mut result = xs.clone();
                result.insert(n, args[1].clone());
                Ok(Value::list(result))
            }
            "delete" => {
                arity(&args, 1)?;
                let xs = receiver.as_list()?;
                let n = args[0].index()?;
                if n >= xs.len() {
                    return Err(Error::new("list deletion index out of range"));
                }
                let mut result = xs.clone();
                result.remove(n);
                Ok(Value::list(result))
            }
            "append" => {
                let mut result = receiver.as_list()?.clone();
                for arg in &args {
                    result.extend(arg.as_list()?.iter().cloned());
                }
                Ok(Value::list(result))
            }
            "take" | "take_last" | "drop" | "drop_last" => {
                arity(&args, 1)?;
                let xs = receiver.as_list()?;
                let n = args[0].index()?;
                if n > xs.len() {
                    return Err(Error::new(format!("list {name} count exceeds list length")));
                }
                let range = match name {
                    "take" => 0..n,
                    "take_last" => xs.len() - n..xs.len(),
                    "drop" => n..xs.len(),
                    "drop_last" => 0..xs.len() - n,
                    _ => unreachable!(),
                };
                Ok(Value::list(xs[range].to_vec()))
            }
            "sublist" | "slice" => {
                arity_range(&args, 1, 2)?;
                let xs = receiver.as_list()?;
                let (start, end) = if name == "slice" {
                    let start = args[0].as_number()?.relative_index(xs.len())?;
                    let end = match args.get(1) {
                        Some(end) => end.as_number()?.relative_index(xs.len())?,
                        None => xs.len(),
                    };
                    (start, end)
                } else if args.len() == 1 {
                    let Value::Range(range) = &args[0] else {
                        return Err(Error::new("sublist with one argument expected a range"));
                    };
                    let bounds = range.slice_bounds(xs.len())?;
                    (bounds.start, bounds.end)
                } else {
                    (args[0].index()?, args[1].index()?)
                };
                let result = xs
                    .get(start..end)
                    .ok_or_else(|| Error::new(format!("invalid list {name} bounds")))?;
                Ok(Value::list(result.to_vec()))
            }
            "sort" => {
                arity_range(&args, 0, 1)?;
                let xs = receiver.as_list()?;
                let callback = args.first();
                if let Some(callback) = callback {
                    callback.callback_arity(2)?;
                }
                stable_list_sort(xs, |left, right| {
                    if let Some(callback) = callback {
                        self.call(callback.clone(), vec![left.clone(), right.clone()], site)
                            .map(|result| result.truthy())
                    } else {
                        binary_inner("<", left.clone(), right.clone()).map(|result| result.truthy())
                    }
                })
                .map(Value::list)
            }
            "contains" | "index" => {
                arity_range(&args, 1, 2)?;
                let xs = receiver.as_list()?;
                let callback = args.get(1);
                if let Some(callback) = callback {
                    // Contracts apply even to an empty receiver. The searched
                    // value is the first comparator argument, as in Rhombus.
                    callback.callback_arity(2)?;
                }
                for (i, element) in xs.iter().enumerate() {
                    let found = if let Some(callback) = callback {
                        self.call(
                            callback.clone(),
                            vec![args[0].clone(), element.clone()],
                            site,
                        )?
                        .truthy()
                    } else {
                        args[0].equals(element)
                    };
                    if found {
                        return Ok(if name == "contains" {
                            Value::Bool(true)
                        } else {
                            Value::Number(Number::integer(i))
                        });
                    }
                }
                Ok(Value::Bool(false))
            }
            "remove" => {
                arity(&args, 1)?;
                let xs = receiver.as_list()?;
                if let Some(index) = xs.iter().position(|element| args[0].equals(element)) {
                    let mut result = xs.clone();
                    result.remove(index);
                    Ok(Value::list(result))
                } else {
                    Ok(receiver)
                }
            }
            "map" | "for_each" | "find" | "find_index" => {
                arity(&args, 1)?;
                let xs = receiver.as_list()?;
                let callback = &args[0];
                callback.callback_arity(1)?;
                let mut result = if name == "map" {
                    Vec::with_capacity(xs.len())
                } else {
                    Vec::new()
                };
                for (i, x) in xs.iter().enumerate() {
                    let value = self.call(callback.clone(), vec![x.clone()], site)?;
                    match name {
                        "map" => result.push(value),
                        "find" if value.truthy() => return Ok(x.clone()),
                        "find_index" if value.truthy() => {
                            return Ok(Value::Number(Number::integer(i)))
                        }
                        _ => {}
                    }
                }
                Ok(match name {
                    "map" => Value::list(result),
                    "for_each" => Value::Void,
                    _ => Value::Bool(false),
                })
            }
            _ => Err(Error::new(format!("unsupported method {name}"))),
        }
    }
}

// Bottom-up stable merging permits fallible, effectful comparisons without
// panicking on inconsistent user comparators or calling them after an error.
// Prefer the left element on ties; scratch space and input remain private.
fn stable_list_sort(
    values: &[Value],
    mut less: impl FnMut(&Value, &Value) -> Result<bool>,
) -> Result<Vec<Value>> {
    let length = values.len();
    let mut current = values.to_vec();
    let mut scratch = Vec::with_capacity(length);
    let mut width = 1;
    while width < length {
        scratch.clear();
        let mut start = 0;
        while start < length {
            let middle = start.saturating_add(width).min(length);
            let end = middle.saturating_add(width).min(length);
            let (mut left, mut right) = (start, middle);
            while left < middle && right < end {
                if less(&current[right], &current[left])? {
                    scratch.push(current[right].clone());
                    right += 1;
                } else {
                    scratch.push(current[left].clone());
                    left += 1;
                }
            }
            scratch.extend_from_slice(&current[left..middle]);
            scratch.extend_from_slice(&current[right..end]);
            start = end;
        }
        std::mem::swap(&mut current, &mut scratch);
        width = width.saturating_mul(2);
    }
    Ok(current)
}

fn io_error(e: std::io::Error) -> Error {
    Error::new(format!("output failed: {e}"))
}
fn arity(args: &[Value], expected: usize) -> Result<()> {
    arity_range(args, expected, expected)
}
fn arity_range(args: &[Value], minimum: usize, maximum: usize) -> Result<()> {
    check_arity(args, minimum, Some(maximum))
}
fn check_arity(args: &[Value], minimum: usize, maximum: Option<usize>) -> Result<()> {
    if args.len() >= minimum && maximum.is_none_or(|max| args.len() <= max) {
        Ok(())
    } else {
        let expected = match maximum {
            Some(maximum) if minimum == maximum => minimum.to_string(),
            Some(maximum) => format!("{minimum} to {maximum}"),
            None => format!("at least {minimum}"),
        };
        Err(Error::new(format!(
            "expected {expected} arguments; got {}",
            args.len()
        )))
    }
}

/// Snapshot a box field for matching, releasing the RefCell borrow before
/// matching nested patterns or executing any subsequent user code.
pub fn try_destructure_box(value: &Value) -> Option<Value> {
    let Value::Box(cell) = value else {
        return None;
    };
    Some(cell.contents.borrow().clone())
}

pub fn destructure_box(value: Value, site: Site) -> Result<Value> {
    try_destructure_box(&value).ok_or_else(|| Error::new("binding pattern expected a box").at(site))
}

/// Validate one list-pattern shape before exposing any of its bindings.
/// A rest match returns one extra value containing the unmatched suffix.
pub fn destructure_list(
    value: Value,
    required: usize,
    rest: bool,
    site: Site,
) -> Result<Vec<Value>> {
    if let Some(matched) = try_destructure_list(&value, required, rest) {
        return Ok(matched);
    }
    let Value::List(values) = value else {
        return Err(Error::new("binding pattern expected a list").at(site));
    };
    let count = if rest { "at least" } else { "exactly" };
    let noun = if required == 1 { "element" } else { "elements" };
    Err(Error::new(format!(
        "binding pattern expected {count} {required} list {noun}, got {}",
        values.len()
    ))
    .at(site))
}

/// Probe a shape without creating bindings or turning a mismatch into an error.
pub fn try_destructure_list(value: &Value, required: usize, rest: bool) -> Option<Vec<Value>> {
    let Value::List(values) = value else {
        return None;
    };
    if values.len() < required || (!rest && values.len() != required) {
        return None;
    }
    let mut matched = values[..required].to_vec();
    if rest {
        matched.push(Value::list(values[required..].to_vec()));
    }
    Some(matched)
}

/// Append one call/list splice, reporting failure at its & source location.
pub fn splice_arguments(args: &mut Vec<Value>, value: Value, site: Site) -> Result<()> {
    match value {
        Value::Range(range) => args.extend(range.to_list().map_err(|e| e.at(site))?),
        value => {
            let values = value.as_list().map_err(|e| e.at(site))?;
            args.extend(values.iter().cloned());
        }
    }
    Ok(())
}

// Validate the complete descriptor before looking at the value, so malformed
// runtime descriptors are errors even when the value is not a function.
fn function_arity_matches(value: &Value, arguments: &str) -> Result<bool> {
    let invalid = || Error::new("invalid Function.of_arity literal descriptor");
    let mut counts = Vec::new();
    let mut keywords = std::collections::HashSet::new();
    for argument in arguments.split(',') {
        let argument = argument.trim();
        if let Some(keyword) = argument.strip_prefix('~') {
            let mut chars = keyword.chars();
            if !chars.next().is_some_and(|c| c == '_' || c.is_alphabetic())
                || !chars.all(|c| c == '_' || c.is_alphanumeric())
                || !keywords.insert(keyword)
            {
                return Err(invalid());
            }
        } else {
            if argument.is_empty() || !argument.bytes().all(|b| b.is_ascii_digit()) {
                return Err(invalid());
            }
            counts.push(
                num_bigint::BigInt::parse_bytes(argument.as_bytes(), 10).ok_or_else(invalid)?,
            );
        }
    }
    let Some((required, maximum)) = value.positional_arity() else {
        return Ok(false);
    };
    let required = num_bigint::BigInt::from(required);
    let maximum = maximum.map(num_bigint::BigInt::from);
    if !counts
        .iter()
        .all(|n| n >= &required && maximum.as_ref().is_none_or(|max| n <= max))
    {
        return Ok(false);
    }
    // All currently supported keyword parameters are optional. User keyword
    // declarations/required keywords are outside the native language subset.
    Ok(keywords
        .iter()
        .all(|keyword| value.keyword_parameters().contains(keyword)))
}

// Compiler descriptors enclose every binary node, so only an operator at the
// outermost level separates its two already-canonical child descriptors.
fn annotation_binary_parts(annotation: &str) -> Option<(&str, &str, bool)> {
    let inner = annotation.strip_prefix('(')?.strip_suffix(')')?;
    let mut depth = 0_i32;
    for (i, ch) in inner.char_indices() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '&' | '|' if depth == 0 => {
                let and = ch == '&';
                if inner[i..].starts_with(if and { "&&" } else { "||" }) {
                    return Some((&inner[..i], &inner[i + 2..], and));
                }
            }
            _ => {}
        }
    }
    None
}

fn numeric_annotation_bound(bound: &str) -> Result<Number> {
    let unsigned = bound.strip_prefix(['+', '-']).unwrap_or(bound);
    if !matches!(bound, "#inf" | "#neginf" | "#nan")
        && (!unsigned.starts_with(|c: char| c.is_ascii_digit())
            || bound.chars().any(char::is_whitespace))
    {
        return Err(Error::new(
            "numeric annotation bound requires a numeric literal",
        ));
    }
    Number::parse(bound)
}

fn interval_annotation_endpoint(endpoint: &str) -> Result<(Number, bool)> {
    let (bound, inclusive) = if let Some(bound) = endpoint.strip_suffix("~exclusive") {
        (bound, false)
    } else {
        (
            endpoint.strip_suffix("~inclusive").unwrap_or(endpoint),
            true,
        )
    };
    Ok((numeric_annotation_bound(bound)?, inclusive))
}

// Parse and validate the whole closed descriptor before inspecting any values.
enum ClosedPredicate<'a> {
    IntegerRange {
        lower: Option<Number>,
        lower_inclusive: bool,
        upper: Option<Number>,
        upper_inclusive: bool,
    },
    NumericInterval {
        integer: bool,
        lower: Number,
        lower_inclusive: bool,
        upper: Number,
        upper_inclusive: bool,
    },
    RealBound(Number, std::cmp::Ordering, bool),
    BoxContents(Box<Self>),
    And(Box<Self>, Box<Self>),
    Or(Box<Self>, Box<Self>),
    Not(Box<Self>),
    Leaf(&'a str),
    Elements(bool, Box<Self>),
    Tuple(Vec<Self>, Option<Box<Self>>),
}
impl<'a> ClosedPredicate<'a> {
    fn parse(annotation: &'a str, depth: usize) -> Result<Self> {
        if depth > 128 {
            return Err(Error::new(
                "annotation nesting exceeds the current runtime limit (128)",
            ));
        }
        if let Some((left, right, and)) = annotation_binary_parts(annotation) {
            let left = Box::new(Self::parse(left, depth + 1)?);
            let right = Box::new(Self::parse(right, depth + 1)?);
            return Ok(if and {
                Self::And(left, right)
            } else {
                Self::Or(left, right)
            });
        }
        if let Some(bounds) = annotation
            .strip_prefix("Int.in(")
            .and_then(|s| s.strip_suffix(')'))
            .filter(|s| !s.contains(','))
        {
            let (operator, lower, upper) = ["<..=", "<..", "..=", ".."]
                .into_iter()
                .find_map(|op| {
                    bounds
                        .split_once(op)
                        .map(|(lower, upper)| (op, lower, upper))
                })
                .ok_or_else(|| {
                    Error::new("Int.in annotation requires a literal range or two bounds")
                })?;
            if lower.is_empty() && operator.starts_with('<')
                || upper.is_empty() && operator.ends_with('=')
            {
                return Err(Error::new(
                    "Int.in range operator is missing a required endpoint",
                ));
            }
            let parse = |bound: &str| -> Result<Option<Number>> {
                if bound.is_empty() {
                    return Ok(None);
                }
                let number = numeric_annotation_bound(bound)?;
                if !matches!(&number, Number::Exact(n) if n.is_integer()) {
                    return Err(Error::new(
                        "Int.in annotation bounds must be exact integers",
                    ));
                }
                Ok(Some(number))
            };
            let lower = parse(lower)?;
            let upper = parse(upper)?;
            if matches!((&lower, &upper), (Some(lower), Some(upper)) if lower.compare(upper) == Some(std::cmp::Ordering::Greater))
            {
                return Err(Error::new(
                    "Int.in range starting point must be less than or equal to ending point",
                ));
            }
            return Ok(Self::IntegerRange {
                lower,
                lower_inclusive: !operator.starts_with('<'),
                upper,
                upper_inclusive: operator.ends_with('='),
            });
        }
        for (root, integer) in [("Real", false), ("Int", true)] {
            if let Some(bounds) = annotation
                .strip_prefix(&format!("{root}.in("))
                .and_then(|s| s.strip_suffix(')'))
            {
                let (lower, upper) = bounds.split_once(',').ok_or_else(|| {
                    Error::new("numeric .in annotation requires two literal bounds")
                })?;
                let (lower, lower_inclusive) = interval_annotation_endpoint(lower)?;
                let (upper, upper_inclusive) = interval_annotation_endpoint(upper)?;
                if integer
                    && (!matches!(&lower, Number::Exact(n) if n.is_integer())
                        || !matches!(&upper, Number::Exact(n) if n.is_integer()))
                {
                    return Err(Error::new(
                        "Int.in annotation bounds must be exact integers",
                    ));
                }
                return Ok(Self::NumericInterval {
                    integer,
                    lower,
                    lower_inclusive,
                    upper,
                    upper_inclusive,
                });
            }
        }
        for (method, direction, inclusive) in [
            ("at_least", std::cmp::Ordering::Greater, true),
            ("above", std::cmp::Ordering::Greater, false),
            ("below", std::cmp::Ordering::Less, false),
            ("at_most", std::cmp::Ordering::Less, true),
        ] {
            if let Some(bound) = annotation
                .strip_prefix(&format!("Real.{method}("))
                .and_then(|s| s.strip_suffix(')'))
            {
                return Ok(Self::RealBound(
                    numeric_annotation_bound(bound)?,
                    direction,
                    inclusive,
                ));
            }
        }
        if let Some(inner) = annotation
            .strip_prefix("!(")
            .and_then(|s| s.strip_suffix(')'))
        {
            return Ok(Self::Not(Box::new(Self::parse(inner, depth + 1)?)));
        }
        if let Some(inner) = annotation
            .strip_prefix("Box.now_of(")
            .and_then(|s| s.strip_suffix(')'))
        {
            return Ok(Self::BoxContents(Box::new(Self::parse(inner, depth + 1)?)));
        }
        for (prefix, nonempty) in [("List.of(", false), ("NonemptyList.of(", true)] {
            if let Some(inner) = annotation
                .strip_prefix(prefix)
                .and_then(|s| s.strip_suffix(')'))
            {
                return Ok(Self::Elements(
                    nonempty,
                    Box::new(Self::parse(inner, depth + 1)?),
                ));
            }
        }
        if let Some(fields) = annotation
            .strip_prefix("List.tuple_of[")
            .or_else(|| annotation.strip_prefix('['))
            .and_then(|s| s.strip_suffix(']'))
        {
            let mut parsed = Vec::new();
            let mut rest = None;
            if !fields.is_empty() {
                let mut delimiters = Vec::new();
                let mut start = 0;
                for (i, ch) in fields
                    .char_indices()
                    .chain(std::iter::once((fields.len(), ',')))
                {
                    match ch {
                        '(' | '[' => delimiters.push(ch),
                        ')' | ']' => {
                            if delimiters.pop() != Some(if ch == ')' { '(' } else { '[' }) {
                                return Err(Error::new("malformed List.tuple_of descriptor"));
                            }
                        }
                        ',' if delimiters.is_empty() => {
                            let field = &fields[start..i];
                            if field == "..." {
                                if i != fields.len() || parsed.is_empty() {
                                    return Err(Error::new("List.tuple_of repetition must follow an annotation and be final"));
                                }
                                rest = Some(Box::new(parsed.pop().unwrap()));
                            } else {
                                parsed.push(Self::parse(field, depth + 1)?);
                            }
                            start = i + 1;
                        }
                        _ => {}
                    }
                }
                if !delimiters.is_empty() {
                    return Err(Error::new("malformed List.tuple_of descriptor"));
                }
            }
            return Ok(Self::Tuple(parsed, rest));
        }
        primitive_annotation_matches(&Value::Void, annotation)?;
        Ok(Self::Leaf(annotation))
    }
    fn matches(&self, value: &Value) -> Result<bool> {
        match self {
            Self::BoxContents(element) => {
                let Value::Box(cell) = value else {
                    return Ok(false);
                };
                element.matches(&cell.contents.borrow())
            }
            Self::And(left, right) => Ok(left.matches(value)? && right.matches(value)?),
            Self::Or(left, right) => Ok(left.matches(value)? || right.matches(value)?),
            Self::Not(inner) => Ok(!inner.matches(value)?),
            Self::IntegerRange {
                lower,
                lower_inclusive,
                upper,
                upper_inclusive,
            } => {
                let Value::Number(number @ Number::Exact(n)) = value else {
                    return Ok(false);
                };
                if !n.is_integer() {
                    return Ok(false);
                }
                let above = lower.as_ref().is_none_or(|lower| {
                    number.compare(lower).is_some_and(|order| {
                        order == std::cmp::Ordering::Greater
                            || *lower_inclusive && order == std::cmp::Ordering::Equal
                    })
                });
                let below = upper.as_ref().is_none_or(|upper| {
                    number.compare(upper).is_some_and(|order| {
                        order == std::cmp::Ordering::Less
                            || *upper_inclusive && order == std::cmp::Ordering::Equal
                    })
                });
                Ok(above && below)
            }
            Self::NumericInterval {
                integer,
                lower,
                lower_inclusive,
                upper,
                upper_inclusive,
            } => {
                let Value::Number(number) = value else {
                    return Ok(false);
                };
                if *integer && !matches!(number, Number::Exact(n) if n.is_integer()) {
                    return Ok(false);
                }
                let above = number.compare(lower).is_some_and(|order| {
                    order == std::cmp::Ordering::Greater
                        || *lower_inclusive && order == std::cmp::Ordering::Equal
                });
                let below = number.compare(upper).is_some_and(|order| {
                    order == std::cmp::Ordering::Less
                        || *upper_inclusive && order == std::cmp::Ordering::Equal
                });
                Ok(above && below)
            }
            Self::RealBound(bound, direction, inclusive) => {
                Ok(matches!(value, Value::Number(number)
                if number.compare(bound).is_some_and(|order| order == *direction || *inclusive && order == std::cmp::Ordering::Equal)))
            }
            Self::Leaf(name) => primitive_annotation_matches(value, name),
            Self::Elements(nonempty, element) => {
                let Value::List(items) = value else {
                    return Ok(false);
                };
                if *nonempty && items.is_empty() {
                    return Ok(false);
                }
                for item in items.iter() {
                    if !element.matches(item)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Self::Tuple(fixed, rest) => {
                let Value::List(items) = value else {
                    return Ok(false);
                };
                if items.len() < fixed.len() || (rest.is_none() && items.len() != fixed.len()) {
                    return Ok(false);
                }
                for (item, predicate) in items.iter().zip(fixed) {
                    if !predicate.matches(item)? {
                        return Ok(false);
                    }
                }
                if let Some(predicate) = rest {
                    for item in &items[fixed.len()..] {
                        if !predicate.matches(item)? {
                            return Ok(false);
                        }
                    }
                }
                Ok(true)
            }
        }
    }
}

/// Predicate-only annotations, validated before traversal and without conversion.
pub fn annotation_matches(value: &Value, annotation: &str) -> Result<bool> {
    if annotation.starts_with("List.of(")
        || annotation.starts_with("NonemptyList.of(")
        || annotation.starts_with("List.tuple_of[")
        || annotation.starts_with('[')
        || annotation.starts_with("!(")
        || annotation.starts_with('(')
        || annotation.starts_with("Box.now_of(")
        || annotation.starts_with("Real.")
        || annotation.starts_with("Int.in(")
    {
        ClosedPredicate::parse(annotation, 0)?.matches(value)
    } else {
        primitive_annotation_matches(value, annotation)
    }
}

fn primitive_annotation_matches(value: &Value, annotation: &str) -> Result<bool> {
    if let Some(arguments) = annotation
        .strip_prefix("Function.of_arity(")
        .and_then(|s| s.strip_suffix(')'))
    {
        return function_arity_matches(value, arguments);
    }
    Ok(match annotation {
        "Any" => true,
        "Never" => false,
        "Boolean" => matches!(value, Value::Bool(_)),
        "True" => value.truthy(),
        "False" => matches!(value, Value::Bool(false)),
        "Number" | "Real" => matches!(value, Value::Number(_)),
        "Exact" => matches!(value, Value::Number(Number::Exact(_))),
        "Inexact" | "Flonum" => matches!(value, Value::Number(Number::Inexact(_))),
        "Int" | "Nat" | "PosInt" | "NegInt" | "NonnegInt" => match value {
            Value::Number(Number::Exact(n)) => {
                n.is_integer()
                    && match annotation {
                        "PosInt" => n.is_positive(),
                        "NegInt" => n.is_negative(),
                        "Nat" | "NonnegInt" => !n.is_negative(),
                        _ => true,
                    }
            }
            _ => false,
        },
        "PosReal" | "NegReal" | "NonnegReal" => match value {
            // Inspect exact signs directly, including huge/tiny rationals.
            Value::Number(Number::Exact(n)) => match annotation {
                "PosReal" => n.is_positive(),
                "NegReal" => n.is_negative(),
                _ => !n.is_negative(),
            },
            // Numeric comparisons intentionally exclude NaN and treat both
            // floating zero signs as nonnegative, never strictly signed.
            Value::Number(Number::Inexact(n)) => match annotation {
                "PosReal" => *n > 0.0,
                "NegReal" => *n < 0.0,
                _ => *n >= 0.0,
            },
            _ => false,
        },
        "Rational" => match value {
            Value::Number(Number::Exact(_)) => true,
            Value::Number(Number::Inexact(n)) => n.is_finite(),
            _ => false,
        },
        "Integral" => match value {
            Value::Number(Number::Exact(n)) => n.is_integer(),
            Value::Number(Number::Inexact(n)) => n.is_finite() && n.fract() == 0.0,
            _ => false,
        },
        "Byte" => {
            matches!(value, Value::Number(Number::Exact(n)) if n.is_integer() && n.to_integer().to_u8().is_some())
        }
        "Char" => matches!(value, Value::Char(_)),
        "Bytes" => value.is_bytes(),
        "ImmutableBytes" => matches!(value, Value::Bytes(_)),
        "MutableBytes" => matches!(value, Value::MutableBytes(_)),
        "BytesNoNull" => value.as_bytes().is_some_and(|bytes| !bytes.contains(&0)),
        "String" | "ReadableString" => matches!(value, Value::String(_)),
        "StringNoNull" => matches!(value, Value::String(text) if !text.contains('\0')),
        "Symbol" => matches!(
            value,
            Value::Symbol(_) | Value::UninternedSymbol(_) | Value::UnreadableSymbol(_)
        ),
        "Keyword" => matches!(value, Value::Keyword(_)),
        "List" => matches!(value, Value::List(_)),
        "NonemptyList" => matches!(value, Value::List(items) if !items.is_empty()),
        "Box" => matches!(value, Value::Box(_)),
        "MutableBox" => matches!(value, Value::Box(cell) if cell.mutable),
        "ImmutableBox" => matches!(value, Value::Box(cell) if !cell.mutable),
        // A predicate only: checking must not instantiate or advance a cursor.
        "Sequence" => matches!(
            value,
            Value::List(_)
                | Value::Bytes(_)
                | Value::MutableBytes(_)
                | Value::String(_)
                | Value::Range(_)
                | Value::ListSequence(_)
                | Value::StringSequence(_)
                | Value::BytesSequence(_)
                | Value::RangeSequence(_)
        ),
        "Function" => matches!(
            value,
            Value::Function(_) | Value::Composed(_) | Value::Builtin(_)
        ),
        "Range" => matches!(value, Value::Range(_)),
        "Void" => matches!(value, Value::Void),
        _ => {
            return Err(Error::new(format!(
                "unsupported primitive annotation {annotation}"
            )))
        }
    })
}

/// Check a primitive predicate annotation and return the same value without
/// conversion or reconstruction, including its shared storage and float bits.
pub fn check_annotation(value: Value, annotation: &str, site: Site) -> Result<Value> {
    check_annotation_context(value, annotation, site, "annotation check failed")
}

/// Function results use the same predicates and preserve the returned value.
pub fn check_result_annotation(value: Value, annotation: &str, site: Site) -> Result<Value> {
    check_annotation_context(value, annotation, site, "function result annotation failed")
}

/// Check an immediate return, or defer a tail transfer's result checks to the
/// trampoline. Wrapping an already checked transfer appends an outer predicate.
pub fn check_result_step(step: Step, annotation: &'static str, result_site: Site) -> Result<Step> {
    Ok(match step {
        Step::Return(value) => {
            Step::Return(check_result_annotation(value, annotation, result_site)?)
        }
        Step::KeywordTailCall {
            function,
            args,
            keywords,
            site,
        } => Step::CheckedKeywordTailCall {
            function,
            args,
            keywords,
            site,
            checks: vec![(annotation, result_site)],
        },
        Step::CheckedKeywordTailCall {
            function,
            args,
            keywords,
            site,
            mut checks,
        } => {
            checks.push((annotation, result_site));
            Step::CheckedKeywordTailCall {
                function,
                args,
                keywords,
                site,
                checks,
            }
        }
        Step::TailCall {
            function,
            args,
            site,
        } => Step::CheckedTailCall {
            function,
            args,
            site,
            checks: vec![(annotation, result_site)],
        },
        Step::CheckedTailCall {
            function,
            args,
            site,
            mut checks,
        } => {
            checks.push((annotation, result_site));
            Step::CheckedTailCall {
                function,
                args,
                site,
                checks,
            }
        }
    })
}

/// Parameter checks run before pattern binding and preserve the incoming value.
pub fn check_parameter_annotation(value: Value, annotation: &str, site: Site) -> Result<Value> {
    check_annotation_context(
        value,
        annotation,
        site,
        "function parameter annotation failed",
    )
}

fn check_annotation_context(
    value: Value,
    annotation: &str,
    site: Site,
    context: &str,
) -> Result<Value> {
    if annotation_matches(&value, annotation).map_err(|e| e.at(site))? {
        Ok(value)
    } else {
        Err(Error::new(format!(
            "{context}: expected {annotation}; given {}",
            value.repr()
        ))
        .at(site))
    }
}

pub fn unary(op: &str, value: Value, site: Site) -> Result<Value> {
    let result = match op {
        "!" => Ok(Value::Bool(!value.truthy())),
        "bits.not" => value
            .as_number()
            .and_then(|n| n.bitwise_not())
            .map(Value::Number),
        "+" => value.as_number().map(|_| value.clone()),
        "-" => value.as_number().map(|n| Value::Number(n.negate())),
        _ => Err(Error::new(format!("unsupported unary operator {op}"))),
    };
    result.map_err(|e| e.at(site))
}

pub fn binary(op: &str, left: Value, right: Value, site: Site) -> Result<Value> {
    binary_inner(op, left, right).map_err(|e| e.at(site))
}
fn binary_inner(op: &str, left: Value, right: Value) -> Result<Value> {
    match op {
        "bits.<<" | "bits.>>" => left
            .as_number()?
            .bitwise_shift(op, right.as_number()?)
            .map(Value::Number),
        "bits.?" => left
            .as_number()?
            .bitwise_test(right.as_number()?)
            .map(Value::Bool),
        "bits.and" | "bits.or" | "bits.xor" => left
            .as_number()?
            .bitwise_binary(op, right.as_number()?)
            .map(Value::Number),
        ".." | "..=" => Ok(Value::Range(Rc::new(range::Range::new(
            &left,
            &right,
            op == "..=",
        )?))),
        "in" | "!in" => {
            let found = match right {
                Value::List(values) => values.iter().any(|element| left.equals(element)),
                Value::Range(range) => range::contains(&range, &left)?,
                _ => {
                    return Err(Error::new(
                        "membership expected a list or range on the right",
                    ))
                }
            };
            Ok(Value::Bool(if op == "!in" { !found } else { found }))
        }
        ".=" | ".!=" | ".<" | ".<=" | ".>" | ".>=" => {
            // Numeric-only operators use exact mixed-number ordering, rather
            // than structural equality or the general comparable protocol.
            let order = left.as_number()?.compare(right.as_number()?);
            use std::cmp::Ordering::{Equal, Greater, Less};
            Ok(Value::Bool(match op {
                ".=" => order == Some(Equal),
                ".!=" => order != Some(Equal),
                ".<" => order == Some(Less),
                ".<=" => matches!(order, Some(Less | Equal)),
                ".>" => order == Some(Greater),
                _ => matches!(order, Some(Greater | Equal)),
            }))
        }
        "==" => Ok(Value::Bool(left.equals(&right))),
        "!=" => Ok(Value::Bool(!left.equals(&right))),
        "<" | "<=" | ">" | ">=" => {
            let order = match (&left, &right) {
                (
                    Value::Symbol(a) | Value::UninternedSymbol(a) | Value::UnreadableSymbol(a),
                    Value::Symbol(b) | Value::UninternedSymbol(b) | Value::UnreadableSymbol(b),
                )
                | (Value::Keyword(a), Value::Keyword(b)) => Some(a.cmp(b)),
                (
                    Value::Symbol(_)
                    | Value::UninternedSymbol(_)
                    | Value::UnreadableSymbol(_)
                    | Value::Keyword(_),
                    _,
                )
                | (
                    _,
                    Value::Symbol(_)
                    | Value::UninternedSymbol(_)
                    | Value::UnreadableSymbol(_)
                    | Value::Keyword(_),
                ) => {
                    return Err(Error::new(
                        "comparison expected two symbols or two keywords of the same kind",
                    ));
                }
                (a, b) if a.is_bytes() && b.is_bytes() => {
                    Some((*a.as_bytes().unwrap()).cmp(&*b.as_bytes().unwrap()))
                }
                (Value::Bytes(_) | Value::MutableBytes(_), _)
                | (_, Value::Bytes(_) | Value::MutableBytes(_)) => {
                    return Err(Error::new("comparison expected two byte strings"))
                }
                (Value::Char(a), Value::Char(b)) => Some(a.cmp(b)),
                (Value::String(a), Value::String(b)) => Some(a.cmp(b)),
                (Value::Char(_) | Value::String(_), _) | (_, Value::Char(_) | Value::String(_)) => {
                    return Err(Error::new(
                        "comparison expected two numbers, two characters, or two strings",
                    ));
                }
                _ => left.as_number()?.compare(right.as_number()?),
            };
            use std::cmp::Ordering::*;
            // Symbols with the same spelling can be unequal. As in the public
            // Symbol comparators, <= and >= require symbol equality at a tie;
            // strict ordering still compares names across all symbol kinds.
            let equal = match &left {
                Value::Symbol(_) | Value::UninternedSymbol(_) | Value::UnreadableSymbol(_) => {
                    left.equals(&right)
                }
                _ => order == Some(Equal),
            };
            Ok(Value::Bool(match op {
                "<" => order == Some(Less),
                "<=" => order == Some(Less) || equal,
                ">" => order == Some(Greater),
                _ => order == Some(Greater) || equal,
            }))
        }
        "+&" => Ok(Value::string(&(left.to_string() + &right.to_string()))),
        "++" => match (left, right) {
            (Value::String(a), Value::String(b)) => Ok(Value::string(&(a.to_string() + &b))),
            (Value::List(a), Value::List(b)) => {
                Ok(Value::list(a.iter().chain(b.iter()).cloned().collect()))
            }
            _ => Err(Error::new("++ expects two strings or two lists")),
        },
        _ => left
            .as_number()?
            .binary(op, right.as_number()?)
            .map(Value::Number),
    }
}

pub fn index(receiver: Value, index: Value, site: Site) -> Result<Value> {
    let get = || -> Result<Value> {
        let n = index.index()?;
        match receiver {
            Value::List(xs) => xs
                .get(n)
                .cloned()
                .ok_or_else(|| Error::new("list index out of range")),
            Value::Bytes(bytes) => bytes
                .get(n)
                .map(|byte| Value::Number(Number::integer(usize::from(*byte))))
                .ok_or_else(|| Error::new("byte string index out of range")),
            Value::MutableBytes(bytes) => bytes
                .borrow()
                .get(n)
                .map(|byte| Value::Number(Number::integer(usize::from(*byte))))
                .ok_or_else(|| Error::new("byte string index out of range")),
            Value::String(s) => string::scalar_get(&s, n),
            _ => Err(Error::new("value is not indexable")),
        }
    };
    get().map_err(|e| e.at(site))
}

/// A successful inline ~is_a check produces void at the statement level.
pub fn check_type(actual: Value, annotation: &str, site: Site) -> Result<()> {
    check_annotation_context(actual, annotation, site, "check failed").map(|_| ())
}

pub fn check_equal(actual: Value, expected: Value, site: Site) -> Result<()> {
    if actual.equals(&expected) {
        Ok(())
    } else {
        Err(Error::new(format!(
            "check failed: got {}; expected {}",
            actual.repr(),
            expected.repr()
        ))
        .at(site))
    }
}

fn reject_keywords(keywords: &[(&str, Value)]) -> Result<()> {
    match keywords.first() {
        Some((name, _)) => Err(Error::new(format!(
            "function does not accept keyword ~{name}"
        ))),
        None => Ok(()),
    }
}
