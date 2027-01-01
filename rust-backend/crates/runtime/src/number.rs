use crate::{Error, Result};
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};
use std::{cmp::Ordering, fmt};

#[derive(Clone, Debug)]
pub enum Number {
    Exact(BigRational),
    Inexact(f64),
}

impl Number {
    pub fn parse(source: &str) -> Result<Self> {
        match source {
            "#inf" => return Ok(Self::Inexact(f64::INFINITY)),
            "#neginf" => return Ok(Self::Inexact(f64::NEG_INFINITY)),
            "#nan" => return Ok(Self::Inexact(f64::NAN)),
            _ => {}
        }
        let s = source.replace('_', "");
        if let Some((numerator, denominator)) = s.split_once('/') {
            let n = BigInt::parse_bytes(numerator.as_bytes(), 10)
                .ok_or_else(|| Error::new("invalid rational numerator"))?;
            let d = BigInt::parse_bytes(denominator.as_bytes(), 10)
                .filter(|d| !d.is_zero())
                .ok_or_else(|| Error::new("invalid rational denominator"))?;
            return Ok(Self::Exact(BigRational::new(n, d)));
        }
        let negative = s.starts_with('-');
        let unsigned = s.trim_start_matches(['+', '-']);
        let (digits, radix) = if let Some(s) = unsigned.strip_prefix("0x") {
            (s, 16)
        } else if let Some(s) = unsigned.strip_prefix("0o") {
            (s, 8)
        } else if let Some(s) = unsigned.strip_prefix("0b") {
            (s, 2)
        } else {
            (unsigned, 10)
        };
        if radix == 10 && s.contains(['.', 'e', 'E']) {
            return s
                .parse()
                .map(Self::Inexact)
                .map_err(|_| Error::new("invalid inexact number"));
        }
        BigInt::parse_bytes(digits.as_bytes(), radix)
            .map(|n| Self::Exact(BigRational::from_integer(if negative { -n } else { n })))
            .ok_or_else(|| Error::new("invalid exact number"))
    }
    /// Principal angle of a real value, without narrowing exact rationals.
    /// Positive reals (including +0.0 and +infinity) give exact zero;
    /// negative reals (including -0.0 and -infinity) give inexact pi.
    pub fn angle(&self) -> Result<Self> {
        let negative = match self {
            Self::Exact(value) => {
                if value.is_zero() {
                    return Err(Error::new("math.angle is undefined for exact zero"));
                }
                value.is_negative()
            }
            Self::Inexact(value) => {
                if value.is_nan() {
                    return Ok(Self::Inexact(f64::NAN));
                }
                value.is_sign_negative()
            }
        };
        Ok(if negative {
            Self::Inexact(std::f64::consts::PI)
        } else {
            Self::integer(0)
        })
    }
    pub fn integer(n: usize) -> Self {
        Self::Exact(BigRational::from_integer(n.into()))
    }
    pub fn index(&self) -> Result<usize> {
        match self {
            Self::Exact(n) if n.is_integer() => n.to_integer().to_usize(),
            _ => None,
        }
        .ok_or_else(|| Error::new("expected a nonnegative exact index that fits in memory"))
    }
    /// Normalize an exact signed slice bound without narrowing arbitrary integers.
    /// Negative values count backward from length; both endpoints are allowed.
    pub fn relative_index(&self, length: usize) -> Result<usize> {
        let n = match self {
            Self::Exact(n) if n.is_integer() => n.to_integer(),
            _ => return Err(Error::new("expected an exact integer slice index")),
        };
        let n = if n.is_negative() {
            n + BigInt::from(length)
        } else {
            n
        };
        n.to_usize()
            .filter(|n| *n <= length)
            .ok_or_else(|| Error::new("slice index out of range"))
    }
    pub fn as_f64(&self) -> f64 {
        match self {
            Self::Inexact(n) => *n,
            Self::Exact(n) => n.to_f64().unwrap_or_else(|| {
                if n.is_negative() {
                    f64::NEG_INFINITY
                } else {
                    f64::INFINITY
                }
            }),
        }
    }
    /// Recover the exact binary rational represented by a finite machine float.
    /// Existing exact values keep their arbitrary precision; non-finite values
    /// have no exact real representation.
    pub fn to_exact(&self) -> Result<Self> {
        match self {
            Self::Exact(_) => Ok(self.clone()),
            Self::Inexact(n) => BigRational::from_float(*n)
                .map(Self::Exact)
                .ok_or_else(|| Error::new("math.exact expected a finite real number")),
        }
    }
    /// Keep rational perfect squares exact. Other exact positive inputs are
    /// rounded only after comparing their root with binary64 boundaries.
    pub fn square_root(&self) -> Result<Self> {
        let negative = || {
            Error::new("math.sqrt requires a nonnegative real; complex results are not implemented")
        };
        match self {
            Self::Inexact(value) => {
                if *value < 0.0 {
                    return Err(negative());
                }
                Ok(Self::Inexact(value.sqrt()))
            }
            Self::Exact(value) => {
                if value.is_negative() {
                    return Err(negative());
                }
                let numerator = value.numer().sqrt();
                let denominator = value.denom().sqrt();
                if &numerator * &numerator == *value.numer()
                    && &denominator * &denominator == *value.denom()
                {
                    Ok(Self::Exact(BigRational::new(numerator, denominator)))
                } else {
                    Ok(Self::Inexact(rounded_square_root(value)))
                }
            }
        }
    }
    /// Real trigonometric functions use radians. Preserve the exact zero
    /// identities before converting any other rational to binary64.
    pub fn trigonometric(&self, op: &str) -> Result<Self> {
        let operation: fn(f64) -> f64 = match op {
            "sin" => f64::sin,
            "cos" => f64::cos,
            "tan" => f64::tan,
            _ => return Err(Error::new(format!("unknown trigonometric operation {op}"))),
        };
        if matches!(self, Self::Exact(value) if value.is_zero()) {
            return Ok(Self::integer(usize::from(op == "cos")));
        }
        Ok(Self::Inexact(operation(self.as_f64())))
    }

    pub fn logarithm(&self, base: Option<&Self>) -> Result<Self> {
        let numerator = self.natural_logarithm()?;
        let Some(base) = base else {
            return Ok(numerator);
        };
        if matches!(base, Self::Exact(value) if value.is_one()) {
            return Err(Error::new("math.log is undefined for exact base 1"));
        }
        let denominator = base.natural_logarithm()?;
        if matches!(&numerator, Self::Exact(value) if value.is_zero()) {
            return Ok(numerator);
        }
        // Logarithmic division follows IEEE floating behavior, including an
        // inexact base 1 whose logarithm is zero. General / stays unchanged.
        Ok(Self::Inexact(numerator.as_f64() / denominator.as_f64()))
    }

    fn natural_logarithm(&self) -> Result<Self> {
        let complex = || {
            Error::new("math.log requires a nonnegative real; complex results are not implemented")
        };
        match self {
            Self::Inexact(value) => {
                if *value < 0.0 {
                    return Err(complex());
                }
                Ok(Self::Inexact(value.ln()))
            }
            Self::Exact(value) => {
                if value.is_negative() {
                    return Err(complex());
                }
                if value.is_zero() {
                    return Err(Error::new("math.log is undefined for exact zero"));
                }
                if value.is_one() {
                    return Ok(Self::integer(0));
                }
                let approximate = self.as_f64();
                if approximate.is_finite() && approximate > 0.0 {
                    return Ok(Self::Inexact(approximate.ln()));
                }
                // Scale only when the original rational cannot be represented
                // as a finite positive float. The mantissa lies in (1/2, 2).
                let exponent = i128::from(value.numer().bits()) - i128::from(value.denom().bits());
                let shift = usize::try_from(exponent.unsigned_abs()).map_err(|_| {
                    Error::new("math.log exact input exceeds platform scaling limits")
                })?;
                let mantissa = if exponent >= 0 {
                    BigRational::new(value.numer().clone(), value.denom() << shift)
                } else {
                    BigRational::new(value.numer() << shift, value.denom().clone())
                };
                Ok(Self::Inexact(
                    Self::Exact(mantissa).as_f64().ln() + exponent as f64 * std::f64::consts::LN_2,
                ))
            }
        }
    }

    /// The sole exact identity is exp(0) = 1; other inputs use binary64.
    pub fn exponential(&self) -> Self {
        if matches!(self, Self::Exact(value) if value.is_zero()) {
            Self::integer(1)
        } else {
            Self::Inexact(self.as_f64().exp())
        }
    }

    pub fn inverse_trigonometric(&self, op: &str) -> Result<Self> {
        if !matches!(op, "asin" | "acos" | "atan") {
            return Err(Error::new(format!(
                "unknown inverse trigonometric operation {op}"
            )));
        }
        if op != "atan" {
            let outside = match self {
                Self::Exact(value) => value.abs() > BigRational::from_integer(BigInt::from(1)),
                Self::Inexact(value) => value.abs() > 1.0,
            };
            if outside {
                return Err(Error::new(format!(
                    "math.{op} requires a real in [-1, 1]; complex results are not implemented"
                )));
            }
        }
        if let Self::Exact(value) = self {
            if (op == "acos" && value.is_one()) || (op != "acos" && value.is_zero()) {
                return Ok(Self::integer(0));
            }
        }
        let value = self.as_f64();
        Ok(Self::Inexact(match op {
            "asin" => value.asin(),
            "acos" => value.acos(),
            _ => value.atan(),
        }))
    }

    /// Two exact coordinates are scaled before float conversion, keeping their
    /// ratio even when both would independently overflow or underflow.
    pub fn arctangent2(&self, x: &Self) -> Result<Self> {
        if let (Self::Exact(y), Self::Exact(x)) = (self, x) {
            if y.is_zero() && x.is_zero() {
                return Err(Error::new("math.atan is undefined for two exact zeros"));
            }
            if y.is_zero() && x.is_positive() {
                return Ok(Self::integer(0));
            }
            let scale = y.abs().max(x.abs());
            let y = Self::Exact(y / &scale).as_f64();
            let x = Self::Exact(x / scale).as_f64();
            return Ok(Self::Inexact(y.atan2(x)));
        }
        let y = self.as_f64();
        let x = x.as_f64();
        // Public exact-zero identity also applies to a nonnegative inexact x,
        // including positive zero, but not negative zero or an unordered NaN.
        if matches!(self, Self::Exact(value) if value.is_zero())
            && x >= 0.0
            && !x.is_sign_negative()
        {
            return Ok(Self::integer(0));
        }
        Ok(Self::Inexact(y.atan2(x)))
    }

    /// Extract a reduced rational component without losing exact precision.
    /// Floats use their exact binary fraction, then convert the component back
    /// to a float. A subnormal's denominator can therefore overflow to infinity.
    pub fn rational_component(&self, numerator: bool) -> Result<Self> {
        let component = |fraction: &BigRational| {
            Self::Exact(BigRational::from_integer(
                if numerator {
                    fraction.numer()
                } else {
                    fraction.denom()
                }
                .clone(),
            ))
        };
        match self {
            Self::Exact(fraction) => Ok(component(fraction)),
            Self::Inexact(value) => {
                let fraction = BigRational::from_float(*value).ok_or_else(|| {
                    Error::new(format!(
                        "math.{} expected a finite rational number",
                        if numerator {
                            "numerator"
                        } else {
                            "denominator"
                        }
                    ))
                })?;
                // Exact coercion loses a zero's sign, but the public numerator
                // preserves it. Denominators are always positive, including 1.0.
                Ok(Self::Inexact(if numerator && *value == 0.0 {
                    *value
                } else {
                    component(&fraction).as_f64()
                }))
            }
        }
    }
    fn bit_integer(&self, context: &str) -> Result<&BigInt> {
        match self {
            Self::Exact(value) if value.is_integer() => Ok(value.numer()),
            _ => Err(Error::new(format!("{context} expected an exact integer"))),
        }
    }
    fn bit_position(&self, context: &str) -> Result<&BigInt> {
        let value = self.bit_integer(context)?;
        if value.is_negative() {
            return Err(Error::new(format!("{context} must be nonnegative")));
        }
        Ok(value)
    }
    // Callers validate that position is nonnegative before using this helper.
    fn bit_right_shift(value: &BigInt, position: &BigInt) -> Result<BigInt> {
        if position >= &BigInt::from(value.bits()) {
            Ok(BigInt::from(if value.is_negative() { -1 } else { 0 }))
        } else {
            Ok(value
                >> position
                    .to_u64()
                    .ok_or_else(|| Error::new("bit position is out of range"))?)
        }
    }
    pub fn bitwise_shift(&self, op: &str, amount: &Self) -> Result<Self> {
        const MAX_LEFT_SHIFT: usize = 1_000_000;
        let value = self.bit_integer(op)?;
        let amount = amount.bit_position(&format!("{op} count"))?;
        let shifted = match op {
            "bits.>>" => Self::bit_right_shift(value, amount)?,
            "bits.<<" if value.is_zero() => BigInt::zero(),
            "bits.<<" => {
                let amount = amount
                    .to_usize()
                    .filter(|&n| n <= MAX_LEFT_SHIFT)
                    .ok_or_else(|| {
                        Error::new("left shift exceeds the current limit (1000000 bits)")
                    })?;
                value << amount
            }
            _ => return Err(Error::new(format!("unsupported bitwise shift {op}"))),
        };
        Ok(Self::Exact(BigRational::from_integer(shifted)))
    }
    pub fn bitwise_test(&self, position: &Self) -> Result<bool> {
        let value = self.bit_integer("bits.?")?;
        let position = position.bit_position("bits.? position")?;
        if position >= &BigInt::from(value.bits()) {
            Ok(value.is_negative())
        } else {
            Ok(value.bit(
                position
                    .to_u64()
                    .ok_or_else(|| Error::new("bit position is out of range"))?,
            ))
        }
    }
    pub fn bitwise_not(&self) -> Result<Self> {
        let value = self.bit_integer("bits.not")?;
        Ok(Self::Exact(BigRational::from_integer(!value)))
    }
    pub fn bitwise_binary(&self, op: &str, other: &Self) -> Result<Self> {
        let left = self.bit_integer(op)?;
        let right = other.bit_integer(op)?;
        let result = match op {
            "bits.and" => left & right,
            "bits.or" => left | right,
            "bits.xor" => left ^ right,
            _ => return Err(Error::new(format!("unsupported bitwise operator {op}"))),
        };
        Ok(Self::Exact(BigRational::from_integer(result)))
    }
    /// Remove identical leading sign bits in the semi-infinite two's-complement
    /// representation. A negative integer's length is the length of its inverse.
    pub fn bit_length(&self) -> Result<Self> {
        let value = self.bit_integer("bits.length")?;
        let length = if value.is_negative() {
            (!value).bits()
        } else {
            value.bits()
        };
        Ok(Self::Exact(BigRational::from_integer(length.into())))
    }
    /// Select [start, end) without narrowing arbitrary-precision positions.
    /// Shifts beyond the stored magnitude saturate to the sign extension; only
    /// an actually constructed mask is subject to the mask-allocation budget.
    pub fn bit_field(&self, start: &Self, end: &Self) -> Result<Self> {
        const MAX_FIELD_MASK_BITS: usize = 1_000_000;
        let value = self.bit_integer("bits.field")?;
        let start = start.bit_position("bits.field start")?;
        let end = end.bit_position("bits.field end")?;
        if end < start {
            return Err(Error::new(
                "bits.field end must be greater than or equal to start",
            ));
        }
        let width = end - start;
        if width.is_zero() {
            return Ok(Self::integer(0));
        }
        let shifted = Self::bit_right_shift(value, start)?;
        if !shifted.is_negative() && width >= BigInt::from(shifted.bits()) {
            return Ok(Self::Exact(BigRational::from_integer(shifted)));
        }
        let width = width
            .to_usize()
            .filter(|&n| n <= MAX_FIELD_MASK_BITS)
            .ok_or_else(|| {
                Error::new("bits.field mask exceeds the current limit (1000000 bits)")
            })?;
        let mask = (BigInt::one() << width) - 1;
        Ok(Self::Exact(BigRational::from_integer(shifted & mask)))
    }
    pub fn negate(&self) -> Self {
        match self {
            Self::Exact(n) => Self::Exact(-n),
            Self::Inexact(n) => Self::Inexact(-n),
        }
    }
    /// Reduce rational divisors using exact fractions throughout. Float inputs
    /// contribute their binary fractions; only the final result is rounded.
    pub fn rational_divisor<'a>(
        values: impl Iterator<Item = Result<&'a Self>>,
        multiple: bool,
    ) -> Result<Self> {
        fn gcd(mut a: BigInt, mut b: BigInt) -> BigInt {
            a = a.abs();
            b = b.abs();
            while !b.is_zero() {
                let remainder = a % &b;
                a = b;
                b = remainder;
            }
            a
        }
        fn lcm(a: &BigInt, b: &BigInt) -> BigInt {
            if a.is_zero() || b.is_zero() {
                BigInt::from(0)
            } else {
                ((a / gcd(a.clone(), b.clone())) * b).abs()
            }
        }
        let mut result = BigRational::from_integer(BigInt::from(u8::from(multiple)));
        let mut first = true;
        let mut inexact = false;
        let mut exact_zero = false;
        let mut inexact_zero = false;
        for value in values {
            let value = value?;
            let fraction = match value {
                Self::Exact(fraction) => {
                    exact_zero |= fraction.is_zero();
                    fraction.clone()
                }
                Self::Inexact(n) => {
                    inexact = true;
                    inexact_zero |= *n == 0.0;
                    BigRational::from_float(*n).ok_or_else(|| {
                        Error::new(format!(
                            "math.{} expected a finite rational number",
                            if multiple { "lcm" } else { "gcd" }
                        ))
                    })?
                }
            };
            if first {
                result = fraction.abs();
                first = false;
                continue;
            }
            result = if multiple {
                BigRational::new(
                    lcm(result.numer(), fraction.numer()),
                    gcd(result.denom().clone(), fraction.denom().clone()),
                )
            } else {
                BigRational::new(
                    gcd(result.numer().clone(), fraction.numer().clone()),
                    lcm(result.denom(), fraction.denom()),
                )
            };
        }
        let result = Self::Exact(result);
        // The public implementation keeps an exact zero absorbing for lcm,
        // except when an inexact zero occurs among the inputs.
        Ok(if !inexact || (multiple && exact_zero && !inexact_zero) {
            result
        } else {
            Self::Inexact(result.as_f64())
        })
    }
    /// Exact rational rounding never converts through a machine float. Halfway
    /// cases round to the even integer, including negative quotients.
    pub fn unary_math(&self, op: &str) -> Result<Self> {
        if !matches!(op, "abs" | "floor" | "ceiling" | "round" | "truncate") {
            return Err(Error::new(format!("unknown unary numeric operation {op}")));
        }
        Ok(match self {
            Self::Inexact(n) => Self::Inexact(match op {
                "abs" => n.abs(),
                "floor" => n.floor(),
                "ceiling" => n.ceil(),
                "round" => n.round_ties_even(),
                _ => n.trunc(),
            }),
            Self::Exact(n) if op == "abs" => Self::Exact(n.abs()),
            Self::Exact(n) => {
                let mut quotient = n.numer() / n.denom();
                let remainder = n.numer() % n.denom();
                match op {
                    "floor" if remainder.is_negative() => quotient -= 1,
                    "ceiling" if remainder.is_positive() => quotient += 1,
                    "round" => {
                        let twice_remainder = remainder.abs() * 2;
                        let beyond_half = twice_remainder > *n.denom();
                        let odd_tie = twice_remainder == *n.denom()
                            && !(&quotient % BigInt::from(2)).is_zero();
                        if beyond_half || odd_tie {
                            if remainder.is_negative() {
                                quotient -= 1;
                            } else {
                                quotient += 1;
                            }
                        }
                    }
                    _ => {}
                }
                Self::Exact(BigRational::from_integer(quotient))
            }
        })
    }
    pub fn binary(&self, op: &str, other: &Self) -> Result<Self> {
        if matches!(op, "div" | "mod" | "rem") {
            return self.integer_binary(op, other);
        }
        if op == "**" {
            // Apply exact constant identities before float conversion or the
            // general exact-power resource guard. In particular, tiny positive
            // exact powers must not underflow to zero before this sign test.
            if matches!(other, Self::Exact(exponent) if exponent.is_zero())
                || matches!(self, Self::Exact(base) if base.is_one())
            {
                return Ok(Self::integer(1));
            }
            if matches!(self, Self::Exact(base) if base.is_zero()) {
                let sign = match other {
                    Self::Exact(exponent) => Some(exponent.cmp(&BigRational::zero())),
                    Self::Inexact(exponent) => exponent.partial_cmp(&0.0),
                };
                match sign {
                    Some(Ordering::Greater) => return Ok(Self::integer(0)),
                    Some(Ordering::Less) => return Err(Error::new("division by zero")),
                    // Inexact zero keeps an inexact identity, and NaN remains
                    // NaN. Neither is the positive/negative exponent case.
                    _ => {}
                }
            }
            if let (Self::Exact(base), Self::Exact(exponent)) = (self, other) {
                if exponent.is_integer() {
                    // Resource bound is explicit, not integer truncation or wrapping.
                    let n = exponent.to_integer().to_i32().filter(|n| n.unsigned_abs() <= 1_000_000)
                        .ok_or_else(|| Error::new("exact exponent exceeds the current native resource limit (1000000)"))?;
                    if base.is_zero() && n < 0 {
                        return Err(Error::new("division by zero"));
                    }
                    return Ok(Self::Exact(base.pow(n)));
                }
                return Err(Error::new(
                    "exact fractional exponents are not implemented yet",
                ));
            }
            let value = self.as_f64().powf(other.as_f64());
            if value.is_nan() && self.as_f64() < 0.0 {
                return Err(Error::new(
                    "complex exponent results are not implemented yet",
                ));
            }
            return Ok(Self::Inexact(value));
        }
        if let (Self::Exact(a), Self::Exact(b)) = (self, other) {
            return Ok(Self::Exact(match op {
                "+" => a + b,
                "-" => a - b,
                "*" => a * b,
                "/" if !b.is_zero() => a / b,
                "/" => return Err(Error::new("division by zero")),
                _ => return Err(Error::new(format!("unknown numeric operation {op}"))),
            }));
        }
        // Exact zero is an identity for addition and absorbing for multiplication,
        // even with inexact operands. Avoid converting it to a floating zero.
        let self_zero = matches!(self, Self::Exact(n) if n.is_zero());
        let other_zero = matches!(other, Self::Exact(n) if n.is_zero());
        if op == "+" {
            if self_zero {
                return Ok(other.clone());
            }
            if other_zero {
                return Ok(self.clone());
            }
        } else if op == "*" && (self_zero || other_zero) {
            return Ok(Self::integer(0));
        }
        let (a, b) = (self.as_f64(), other.as_f64());
        Ok(Self::Inexact(match op {
            "+" => a + b,
            "-" => a - b,
            "*" => a * b,
            "/" => a / b,
            _ => return Err(Error::new(format!("unknown numeric operation {op}"))),
        }))
    }
    fn integer_binary(&self, op: &str, other: &Self) -> Result<Self> {
        fn integer(n: &Number) -> Result<BigInt> {
            match n {
                Number::Exact(n) if n.is_integer() => Ok(n.to_integer()),
                Number::Inexact(n) if n.is_finite() && n.fract() == 0.0 => {
                    Ok(BigRational::from_float(*n).unwrap().to_integer())
                }
                _ => Err(Error::new("expected integer operands")),
            }
        }
        let (a, b) = (integer(self)?, integer(other)?);
        if b.is_zero() {
            return Err(Error::new("division by zero"));
        }
        let n = match op {
            "div" => &a / &b,
            "rem" => &a % &b,
            "mod" => {
                let r = &a % &b;
                if !r.is_zero() && r.is_negative() != b.is_negative() {
                    r + &b
                } else {
                    r
                }
            }
            _ => unreachable!(),
        };
        let exact = Self::Exact(BigRational::from_integer(n));
        if matches!(self, Self::Inexact(_)) || matches!(other, Self::Inexact(_)) {
            Ok(Self::Inexact(exact.as_f64()))
        } else {
            Ok(exact)
        }
    }
    pub fn compare(&self, other: &Self) -> Option<Ordering> {
        match (self, other) {
            (Self::Exact(a), Self::Exact(b)) => Some(a.cmp(b)),
            (Self::Inexact(a), Self::Inexact(b)) => a.partial_cmp(b),
            (Self::Exact(a), Self::Inexact(b)) => {
                if b.is_nan() {
                    None
                } else if *b == f64::INFINITY {
                    Some(Ordering::Less)
                } else if *b == f64::NEG_INFINITY {
                    Some(Ordering::Greater)
                } else {
                    Some(a.cmp(&BigRational::from_float(*b).unwrap()))
                }
            }
            (Self::Inexact(_), Self::Exact(_)) => other.compare(self).map(Ordering::reverse),
        }
    }
    /// Rhombus equality distinguishes exactness and signed zero.
    pub fn equals(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Exact(a), Self::Exact(b)) => a == b,
            (Self::Inexact(a), Self::Inexact(b)) => {
                a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan()
            }
            _ => false,
        }
    }
}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exact(n) if n.is_integer() => write!(f, "{}", n.to_integer()),
            Self::Exact(n) => write!(f, "{n}"),
            Self::Inexact(n) if n.is_nan() => write!(f, "#nan"),
            Self::Inexact(n) if *n == f64::INFINITY => write!(f, "#inf"),
            Self::Inexact(n) if *n == f64::NEG_INFINITY => write!(f, "#neginf"),
            Self::Inexact(n) => write!(f, "{n:?}"),
        }
    }
}

/// Find the adjacent nonnegative binary64 values by monotone bit-pattern order,
/// comparing squares exactly instead of first overflowing/underflowing a float
/// conversion of the input. Then compare with the exact squared midpoint.
fn rounded_square_root(value: &BigRational) -> f64 {
    const MAX_BITS: u64 = 0x7fef_ffff_ffff_ffff;
    let two = BigRational::from_integer(BigInt::from(2));
    let maximum = BigRational::from_float(f64::MAX).unwrap();
    if value >= &(&maximum * &maximum) {
        // Infinity has no rational value. Its rounding boundary is halfway
        // between the largest finite value and the next binade's 2^1024.
        let next = BigRational::from_integer(BigInt::one() << 1024usize);
        let boundary = (maximum + next) / &two;
        return if value < &(&boundary * &boundary) {
            f64::MAX
        } else {
            f64::INFINITY
        };
    }
    let mut lower = 0u64;
    let mut upper = MAX_BITS;
    while upper - lower > 1 {
        let middle = lower + (upper - lower) / 2;
        let candidate = BigRational::from_float(f64::from_bits(middle)).unwrap();
        if &candidate * &candidate <= *value {
            lower = middle;
        } else {
            upper = middle;
        }
    }
    let low = BigRational::from_float(f64::from_bits(lower)).unwrap();
    let high = BigRational::from_float(f64::from_bits(upper)).unwrap();
    let boundary = (low + high) / two;
    match value.cmp(&(&boundary * &boundary)) {
        Ordering::Less => f64::from_bits(lower),
        Ordering::Greater => f64::from_bits(upper),
        Ordering::Equal => f64::from_bits(if lower & 1 == 0 { lower } else { upper }),
    }
}
