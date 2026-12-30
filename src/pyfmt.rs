//! Python-compatible numeric and string helpers (rounding, `sum()`, `:g`,
//! `:,.1f`, `:+,.1f`, `html.escape(quote=False)`, `float()`, `repr()`).

/// CPython 3.12 builtin `sum()` over floats: Neumaier compensated summation.
pub fn py_sum(values: &[f64]) -> f64 {
    let mut f_result = 0.0f64;
    let mut c_sum = 0.0f64;
    let mut started = false;
    for &x in values {
        if !started {
            f_result = x;
            started = true;
            continue;
        }
        let t = f_result + x;
        if f_result.abs() >= x.abs() {
            c_sum += (f_result - t) + x;
        } else {
            c_sum += (x - t) + f_result;
        }
        f_result = t;
    }
    if !started {
        return 0.0;
    }
    f_result + c_sum
}

/// Python `round(value, ndigits)` for small non-negative `ndigits`:
/// the binary value is rounded to the nearest decimal (ties to even) and parsed
/// back to the nearest double.
pub fn round_ndigits(value: f64, ndigits: usize) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let text = format!("{:.*}", ndigits, value);
    text.parse::<f64>().unwrap_or(value)
}

/// Python `round(value, 1)`.
pub fn round1(value: f64) -> f64 {
    round_ndigits(value, 1)
}

/// Python `round(value, 3)`.
pub fn round3(value: f64) -> f64 {
    round_ndigits(value, 3)
}

fn group_integer_digits(int_part: &str) -> String {
    let mut out = String::with_capacity(int_part.len() + int_part.len() / 3);
    let len = int_part.len();
    for (i, ch) in int_part.chars().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Insert thousands separators into the integer part of a fixed-point number.
fn add_commas(formatted: &str) -> String {
    let (sign, rest) = if let Some(stripped) = formatted.strip_prefix('-') {
        ("-", stripped)
    } else if let Some(stripped) = formatted.strip_prefix('+') {
        ("+", stripped)
    } else {
        ("", formatted)
    };
    match rest.split_once('.') {
        Some((int_part, frac)) => format!("{}{}.{}", sign, group_integer_digits(int_part), frac),
        None => format!("{}{}", sign, group_integer_digits(rest)),
    }
}

/// Python `f"{value:,.1f}"`.
pub fn fmt_ms(value: f64) -> String {
    add_commas(&format!("{:.1}", value))
}

/// Python `f"{value:+,.1f}"`.
pub fn fmt_signed_ms(value: f64) -> String {
    add_commas(&format!("{:+.1}", value))
}

/// Python `f"{value:.1f}%"`, or `n/a` for `None`.
pub fn fmt_pct(value: Option<f64>) -> String {
    match value {
        None => "n/a".to_string(),
        Some(v) => format!("{:.1}%", v),
    }
}

/// Python `f"{value:+.1f}%"`, or `n/a` for `None`.
pub fn fmt_signed_pct(value: Option<f64>) -> String {
    match value {
        None => "n/a".to_string(),
        Some(v) => format!("{:+.1}%", v),
    }
}

/// Python `f"{value:g}"` (default precision 6).
pub fn fmt_g(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 {
            "inf".to_string()
        } else {
            "-inf".to_string()
        };
    }
    if value == 0.0 {
        return if value.is_sign_negative() {
            "-0".to_string()
        } else {
            "0".to_string()
        };
    }
    // 6 significant digits, rounded like Python's printf-style %g.
    let sci = format!("{:.5e}", value);
    let (mant, exp_text) = sci.split_once('e').unwrap_or((sci.as_str(), "0"));
    let exp: i32 = exp_text.parse().unwrap_or(0);
    let (sign, mant) = match mant.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", mant),
    };
    let digits: String = mant.chars().filter(|c| c.is_ascii_digit()).collect();
    if !(-4..6).contains(&exp) {
        // Exponential form: trim trailing zeros of the mantissa.
        let mut trimmed = mant.to_string();
        if trimmed.contains('.') {
            while trimmed.ends_with('0') {
                trimmed.pop();
            }
            if trimmed.ends_with('.') {
                trimmed.pop();
            }
        }
        let exp_sign = if exp < 0 { '-' } else { '+' };
        format!("{}{}e{}{:02}", sign, trimmed, exp_sign, exp.abs())
    } else {
        // Fixed form: place the decimal point using the exponent.
        let point = 1 + exp;
        let mut out = if point <= 0 {
            format!("0.{}{}", "0".repeat((-point) as usize), digits)
        } else if (point as usize) >= digits.len() {
            format!("{}{}", digits, "0".repeat(point as usize - digits.len()))
        } else {
            format!(
                "{}.{}",
                &digits[..point as usize],
                &digits[point as usize..]
            )
        };
        if out.contains('.') {
            while out.ends_with('0') {
                out.pop();
            }
            if out.ends_with('.') {
                out.pop();
            }
        }
        format!("{}{}", sign, out)
    }
}

/// `" ".join(text.split())` — split on Unicode whitespace and join with one space.
pub fn collapse_ws(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Python `html.escape(text, quote=False)`.
pub fn html_escape_no_quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Python `str.ljust(width)` for space fill.
pub fn ljust(text: &str, width: usize) -> String {
    let len = text.chars().count();
    if len >= width {
        text.to_string()
    } else {
        format!("{}{}", text, " ".repeat(width - len))
    }
}

/// Python `str.rjust(width)` for space fill.
pub fn rjust(text: &str, width: usize) -> String {
    let len = text.chars().count();
    if len >= width {
        text.to_string()
    } else {
        format!("{}{}", " ".repeat(width - len), text)
    }
}

/// Python `str.center(width)` for space fill (CPython's asymmetric padding rule).
pub fn center(text: &str, width: usize) -> String {
    let len = text.chars().count();
    if len >= width {
        return text.to_string();
    }
    let marg = width - len;
    let left = marg / 2 + (marg & width & 1);
    let right = marg - left;
    format!("{}{}{}", " ".repeat(left), text, " ".repeat(right))
}

/// Python `float(text)` — whitespace, sign, `inf`/`infinity`/`nan`, exponents and
/// digit-group underscores (`1_000.5`). Returns `None` where Python raises `ValueError`.
pub fn parse_py_float(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let (negative, body) = if let Some(rest) = lower.strip_prefix('+') {
        (false, rest)
    } else if let Some(rest) = lower.strip_prefix('-') {
        (true, rest)
    } else {
        (false, lower.as_str())
    };
    if body == "inf" || body == "infinity" {
        return Some(if negative {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        });
    }
    if body == "nan" {
        return Some(if negative { -f64::NAN } else { f64::NAN });
    }
    let chars: Vec<char> = body.chars().collect();
    let n = chars.len();
    let mut i = 0usize;
    let mut digits_seen = 0usize;
    let mut cleaned = String::new();
    if negative {
        cleaned.push('-');
    }
    let mut last_was_digit = false;
    // integer part
    while i < n {
        let c = chars[i];
        if c.is_ascii_digit() {
            cleaned.push(c);
            digits_seen += 1;
            last_was_digit = true;
            i += 1;
        } else if c == '_' {
            if !last_was_digit || i + 1 >= n || !chars[i + 1].is_ascii_digit() {
                return None;
            }
            last_was_digit = false;
            i += 1;
        } else {
            break;
        }
    }
    let mut seen_dot = false;
    if i < n && chars[i] == '.' {
        seen_dot = true;
        cleaned.push('.');
        i += 1;
        last_was_digit = false;
        while i < n {
            let c = chars[i];
            if c.is_ascii_digit() {
                cleaned.push(c);
                digits_seen += 1;
                last_was_digit = true;
                i += 1;
            } else if c == '_' {
                if !last_was_digit || i + 1 >= n || !chars[i + 1].is_ascii_digit() {
                    return None;
                }
                last_was_digit = false;
                i += 1;
            } else {
                break;
            }
        }
    }
    if digits_seen == 0 {
        return None;
    }
    let _ = seen_dot;
    if i < n && (chars[i] == 'e' || chars[i] == 'E') {
        cleaned.push('e');
        i += 1;
        if i < n && (chars[i] == '+' || chars[i] == '-') {
            cleaned.push(chars[i]);
            i += 1;
        }
        let mut exp_digits = 0usize;
        let mut exp_last_digit = false;
        while i < n {
            let c = chars[i];
            if c.is_ascii_digit() {
                cleaned.push(c);
                exp_digits += 1;
                exp_last_digit = true;
                i += 1;
            } else if c == '_' {
                if !exp_last_digit || i + 1 >= n || !chars[i + 1].is_ascii_digit() {
                    return None;
                }
                exp_last_digit = false;
                i += 1;
            } else {
                break;
            }
        }
        if exp_digits == 0 {
            return None;
        }
    }
    if i != n {
        return None;
    }
    cleaned.parse::<f64>().ok()
}

fn is_printable_py(c: char) -> bool {
    if c == ' ' {
        return true;
    }
    let code = c as u32;
    if c.is_control() {
        return false;
    }
    // Format / separator / private-use code points Python treats as non-printable.
    !(matches!(code, 0x00AD)
        || (0x2000..=0x200F).contains(&code)
        || (0x2028..=0x202F).contains(&code)
        || (0x205F..=0x206F).contains(&code)
        || (0xE000..=0xF8FF).contains(&code)
        || code == 0xFEFF)
}

/// Python `repr(text)` for a `str` (used in `invalid time value {raw!r}` messages).
pub fn py_repr_str(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::new();
    out.push(quote);
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if is_printable_py(c) => out.push(c),
            c => {
                let code = c as u32;
                if code <= 0xFF {
                    out.push_str(&format!("\\x{:02x}", code));
                } else if code <= 0xFFFF {
                    out.push_str(&format!("\\u{:04x}", code));
                } else {
                    out.push_str(&format!("\\U{:08x}", code));
                }
            }
        }
    }
    out.push(quote);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neumaier_sum_matches_cpython_examples() {
        assert_eq!(py_sum(&[]), 0.0);
        let values = [0.1, 0.1, 0.1];
        // naive sum gives 0.30000000000000004, CPython 3.12 sum gives 0.30000000000000004 too
        assert_eq!(py_sum(&values), 0.30000000000000004);
        let values = [1e100, 1.0, -1e100, 1.0];
        // compensated: 2.0; naive: 1.0
        assert_eq!(py_sum(&values), 2.0);
    }

    #[test]
    fn rounding_matches_python() {
        assert_eq!(round1(2.675), 2.7);
        assert_eq!(round1(0.25), 0.2);
        assert_eq!(round1(0.35), 0.3);
        assert_eq!(round1(12.345678), 12.3);
        assert_eq!(round1(1.25), 1.2);
        assert_eq!(round1(1.35), 1.4);
        assert_eq!(round3(7599.0 / 1000.0), 7.599);
        assert_eq!(round1(1e15 + 0.5), 1e15 + 0.5);
    }

    #[test]
    fn ms_formatting_has_commas_and_sign() {
        assert_eq!(fmt_ms(1234.56), "1,234.6");
        assert_eq!(fmt_ms(0.0), "0.0");
        assert_eq!(fmt_ms(-1234567.89), "-1,234,567.9");
        assert_eq!(fmt_ms(999.94), "999.9");
        assert_eq!(fmt_signed_ms(1234.56), "+1,234.6");
        assert_eq!(fmt_signed_ms(-3.04), "-3.0");
        assert_eq!(fmt_signed_ms(0.0), "+0.0");
    }

    #[test]
    fn percent_formatting() {
        assert_eq!(fmt_pct(None), "n/a");
        assert_eq!(fmt_pct(Some(12.34)), "12.3%");
        assert_eq!(fmt_signed_pct(None), "n/a");
        assert_eq!(fmt_signed_pct(Some(12.34)), "+12.3%");
        assert_eq!(fmt_signed_pct(Some(-3.5)), "-3.5%");
    }

    #[test]
    fn g_formatting_matches_python() {
        assert_eq!(fmt_g(20.0), "20");
        assert_eq!(fmt_g(20.5), "20.5");
        assert_eq!(fmt_g(100.0), "100");
        assert_eq!(fmt_g(0.5), "0.5");
        assert_eq!(fmt_g(0.0001), "0.0001");
        assert_eq!(fmt_g(0.00001), "1e-05");
        assert_eq!(fmt_g(1000000.0), "1e+06");
        assert_eq!(fmt_g(1234567.0), "1.23457e+06");
        assert_eq!(fmt_g(0.0), "0");
        assert_eq!(fmt_g(1.5), "1.5");
        assert_eq!(fmt_g(0.000123456), "0.000123456");
    }

    #[test]
    fn float_parsing_matches_python() {
        assert_eq!(parse_py_float("0.5"), Some(0.5));
        assert_eq!(parse_py_float(" 1.5e-3 "), Some(0.0015));
        assert_eq!(parse_py_float("+2"), Some(2.0));
        assert_eq!(parse_py_float("-0"), Some(-0.0));
        assert_eq!(parse_py_float("1_0"), Some(10.0));
        assert_eq!(parse_py_float("1_000.5_5"), Some(1000.55));
        assert!(parse_py_float("inf").unwrap().is_infinite());
        assert!(parse_py_float("-Infinity").unwrap().is_infinite());
        assert!(parse_py_float("NaN").unwrap().is_nan());
        assert_eq!(parse_py_float("1e999"), Some(f64::INFINITY));
        for bad in [
            "abc", "-1x", "", "  ", "1__0", "_1", "1_", "1e", "1e_5", "0x10", "1.2.3", "--1",
        ] {
            assert_eq!(parse_py_float(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn html_escape_matches_python() {
        assert_eq!(
            html_escape_no_quote("a < b & c > d \"q\" 's'"),
            "a &lt; b &amp; c &gt; d \"q\" 's'"
        );
    }

    #[test]
    fn padding_helpers_match_python() {
        assert_eq!(ljust("ab", 5), "ab   ");
        assert_eq!(ljust("abcdef", 3), "abcdef");
        assert_eq!(rjust("ab", 5), "   ab");
        assert_eq!(center("ab", 5), "  ab ");
        assert_eq!(center("a", 4), " a  ");
        assert_eq!(center("ab", 4), " ab ");
        assert_eq!(center("abc", 4), "abc ");
        assert_eq!(center("abc", 5), " abc ");
    }

    #[test]
    fn repr_matches_python() {
        assert_eq!(py_repr_str("abc"), "'abc'");
        assert_eq!(py_repr_str("a'b"), "\"a'b\"");
        assert_eq!(py_repr_str("a'\"b"), "'a\\'\"b'");
        assert_eq!(py_repr_str("a\\b"), "'a\\\\b'");
        assert_eq!(py_repr_str("a\nb\tc"), "'a\\nb\\tc'");
        assert_eq!(py_repr_str(""), "''");
    }

    #[test]
    fn collapse_ws_matches_split_join() {
        assert_eq!(
            collapse_ws("  line one\n   line two  "),
            "line one line two"
        );
        assert_eq!(collapse_ws("\t\n"), "");
    }
}
