//! Parsing and formatting of engineering values between `schemd` labels and
//! SPICE numeric literals.

/// Parsed physical unit family for formatting SPICE values back into `schemd`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitKind {
    /// Resistance in Ohms (`\Omega`).
    Ohm,
    /// Capacitance in Farads (`F`).
    Farad,
    /// Inductance in Henries (`H`).
    Henry,
    /// Voltage in Volts (`V`).
    Volt,
    /// Current in Amperes (`A`).
    Amp,
    /// Dimensionless number or gain.
    Dimensionless,
}

/// Parsed engineering value with its numeric magnitude in base SI units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EngineeringValue {
    /// Value in base SI units (e.g., `10_000.0` for `10 k\Omega`).
    pub si: f64,
}

impl EngineeringValue {
    /// Format as a compact, valid SPICE numeric literal (e.g. `10k`, `100n`, `1Meg`).
    #[must_use]
    pub fn to_spice(self) -> String {
        format_spice_number(self.si)
    }

    /// Format as a human-readable `schemd` display label with LaTeX unit syntax.
    #[must_use]
    pub fn to_schemd_label(self, unit: UnitKind) -> String {
        let abs = self.si.abs();
        let (scale, prefix) = if abs == 0.0 {
            (1.0, "")
        } else if abs >= 1e12 {
            (1e12, "T")
        } else if abs >= 1e9 {
            (1e9, "G")
        } else if abs >= 1e6 {
            (1e6, "M")
        } else if abs >= 1e3 {
            (1e3, "k")
        } else if abs >= 1.0 {
            (1.0, "")
        } else if abs >= 1e-3 {
            (1e-3, "m")
        } else if abs >= 1e-6 {
            (1e-6, "\\mu ")
        } else if abs >= 1e-9 {
            (1e-9, "n")
        } else if abs >= 1e-12 {
            (1e-12, "p")
        } else {
            (1e-15, "f")
        };
        let num = trim_float(self.si / scale);
        let unit_str = match unit {
            UnitKind::Ohm => "\\Omega",
            UnitKind::Farad => "F",
            UnitKind::Henry => "H",
            UnitKind::Volt => "V",
            UnitKind::Amp => "A",
            UnitKind::Dimensionless => "",
        };
        if prefix.is_empty() && unit_str.is_empty() {
            num
        } else if prefix == "\\mu " {
            if unit_str.is_empty() {
                format!("{num} \\mu")
            } else {
                format!("{num} \\mu {unit_str}")
            }
        } else {
            format!("{num} {prefix}{unit_str}")
        }
    }
}

/// Format a floating-point SI value into canonical SPICE notation (`10k`, `1Meg`, `100n`, `4.7u`).
#[must_use]
pub fn format_spice_number(si: f64) -> String {
    if !si.is_finite() {
        return "0".to_owned();
    }
    let abs = si.abs();
    if abs == 0.0 {
        return "0".to_owned();
    }
    let (scale, suffix) = if abs >= 1e18 {
        return format!("{si:e}");
    } else if abs >= 1e12 {
        (1e12, "T")
    } else if abs >= 1e9 {
        (1e9, "G")
    } else if abs >= 1e6 {
        (1e6, "Meg")
    } else if abs >= 1e3 {
        (1e3, "k")
    } else if abs >= 1.0 {
        (1.0, "")
    } else if abs >= 1e-3 {
        (1e-3, "m")
    } else if abs >= 1e-6 {
        (1e-6, "u")
    } else if abs >= 1e-9 {
        (1e-9, "n")
    } else if abs >= 1e-12 {
        (1e-12, "p")
    } else if abs >= 1e-15 {
        (1e-15, "f")
    } else {
        return format!("{si:e}");
    };
    format!("{}{suffix}", trim_float(si / scale))
}

fn trim_float(v: f64) -> String {
    if !v.is_finite() || v.abs() >= 1e12 {
        return format!("{v:e}");
    }
    let rounded = (v * 1e6).round() / 1e6;
    if (rounded - rounded.round()).abs() < 1e-9 {
        format!("{}", rounded.round() as i64)
    } else {
        let s = format!("{rounded:.6}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

/// Clean a `schemd` display label by removing LaTeX math delimiters and commands,
/// preserving SI prefixes (`\mu` -> `u`, `\Omega` -> stripped).
fn normalize_label(raw: &str) -> std::borrow::Cow<'_, str> {
    normalize_label_with(raw, "")
}

/// [`normalize_label`] with `ohm` written for every ohm sign.
fn normalize_label_with<'a>(raw: &'a str, ohm: &str) -> std::borrow::Cow<'a, str> {
    let s = raw.trim();
    // Strip wrapping $...$ if present.
    let s = s
        .strip_prefix('$')
        .and_then(|t| t.strip_suffix('$'))
        .unwrap_or(s);
    if s.is_ascii() && !s.contains(['\\', '{', '}']) {
        return std::borrow::Cow::Borrowed(s.trim());
    }
    // Replace common LaTeX tokens before stripping braces.
    let mut out = s
        .replace("\\Omega", ohm)
        .replace("\\omega", ohm)
        .replace("\\ohm", ohm)
        .replace("\\mu ", "u")
        .replace("\\mu", "u")
        .replace("\\mathrm{", "")
        .replace("\\text{", "")
        .replace("\\,", " ")
        .replace("\\ ", " ")
        .replace(['Ω', 'Ω'], ohm)
        .replace(['µ', 'μ'], "u");
    out.retain(|c| c != '{' && c != '}');
    std::borrow::Cow::Owned(out.trim().to_owned())
}

/// Parse an engineering number from a `schemd` display label (e.g. `"10 k\Omega"`,
/// `"4.7 \mu F"`, `"4k7"`, `"1 M\Omega"`, `"-5 V"`, `"2R2"`).
///
/// Note that uppercase `M` in a `schemd` label is interpreted as **Mega** ($10^6$),
/// while lowercase `m` is interpreted as **milli** ($10^{-3}$).
#[must_use]
pub fn parse_schemd_value(label: &str) -> Option<EngineeringValue> {
    let cleaned = normalize_label(label);
    if cleaned.is_empty() {
        return None;
    }
    // Strip leading "DC" or "AC" if followed by whitespace.
    let mut body = cleaned.as_ref();
    if let Some((prefix, rest)) = body.split_once(char::is_whitespace) {
        if prefix.eq_ignore_ascii_case("dc") || prefix.eq_ignore_ascii_case("ac") {
            body = rest.trim_start();
        }
    }
    // Try compact RKM / IEC notation first (e.g. `4k7`, `2R2`, `4u7`, `1M5`, `10n`).
    if let Some(si) = parse_rkm(body) {
        return Some(EngineeringValue { si });
    }
    parse_number_and_suffix(body, false).map(|si| EngineeringValue { si })
}

/// Unit text of a label that [`parse_schemd_value`] accepts, without the SI
/// prefix: `"4.7 \mu F"` gives `F`, `"10 k"` gives an empty string.
pub(crate) fn label_unit(label: &str) -> String {
    let body = normalize_label_with(label, "ohm");
    let digit = |c: char| c.is_ascii_digit();
    let tail: String = body
        .rsplit(digit)
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '.')
        .collect();
    if tail.is_empty() {
        // In `2R2` the letter is the decimal point and the unit.
        let point = body.trim_end_matches(digit).chars().next_back();
        return if matches!(point, Some('R' | 'r')) {
            "ohm".to_owned()
        } else {
            String::new()
        };
    }
    // Split off the prefix that `parse_number_and_suffix` reads.
    let prefix = if tail.get(..3).is_some_and(|p| p.eq_ignore_ascii_case("meg")) {
        3
    } else if tail == "f"
        || tail.starts_with(['t', 'T', 'g', 'G', 'm', 'M', 'k', 'K', 'u', 'U'])
        || tail.starts_with(['n', 'N', 'p', 'P'])
        || (tail.len() > 1 && tail.starts_with(['f', 'F']))
    {
        1
    } else {
        0
    };
    tail[prefix..].to_owned()
}

/// Parse a SPICE numeric token (case-insensitive suffixes: `meg` = $10^6$,
/// `m` = $10^{-3}$, `k` = $10^3$, `u` = $10^{-6}$, `n` = $10^{-9}$, `p` = $10^{-12}$,
/// `f` = $10^{-15}$, `g` = $10^9$, `t` = $10^{12}$, `mil` = $25.4 \times 10^{-6}$).
#[must_use]
pub fn parse_spice_value(token: &str) -> Option<EngineeringValue> {
    let t = token.trim();
    if t.is_empty() {
        return None;
    }
    parse_number_and_suffix(t, true).map(|si| EngineeringValue { si })
}

/// Parse a turns ratio like `"2:1"` or `"1:10"` from a transformer label.
#[must_use]
pub fn parse_turns_ratio(label: &str) -> Option<(f64, f64)> {
    let cleaned = normalize_label(label);
    let (a, b) = cleaned.split_once(':')?;
    let n1: f64 = a.trim().parse().ok()?;
    let n2: f64 = b.trim().parse().ok()?;
    if n1 > 0.0 && n2 > 0.0 && n1.is_finite() && n2.is_finite() {
        Some((n1, n2))
    } else {
        None
    }
}

fn parse_rkm(s: &str) -> Option<f64> {
    // Only single-token RKM strings like "4k7", "2R2", "1M5", "4u7", "3n3", "2p2".
    if s.contains(char::is_whitespace) || s.contains('.') {
        return None;
    }
    let bytes = s.as_bytes();
    let mut i = 0;
    if bytes.first().is_some_and(|&b| b == b'+' || b == b'-') {
        i = 1;
    }
    let start_digits = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == start_digits || i >= bytes.len() {
        return None;
    }
    let sep = bytes[i] as char;
    let mult = match sep {
        'R' | 'r' => 1.0,
        'k' | 'K' => 1e3,
        'M' => 1e6,
        'G' => 1e9,
        'm' => 1e-3,
        'u' => 1e-6,
        'n' => 1e-9,
        'p' => 1e-12,
        'f' => 1e-15,
        _ => return None,
    };
    let frac = &s[i + 1..];
    if frac.is_empty() || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let combined = format!("{}.{}", &s[..i], frac);
    let val: f64 = combined.parse().ok()?;
    if val.is_finite() {
        Some(val * mult)
    } else {
        None
    }
}

fn parse_number_and_suffix(s: &str, spice_case_insensitive: bool) -> Option<f64> {
    let bytes = s.as_bytes();
    let mut i = 0;
    if bytes.first().is_some_and(|&b| b == b'+' || b == b'-') {
        i += 1;
    }
    let mut has_digit = false;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        has_digit = true;
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b'.' {
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            has_digit = true;
            i += 1;
        }
    }
    if !has_digit {
        return None;
    }
    // Optional scientific exponent e.g. 1e-6 or 2.5E+3.
    let save = i;
    if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
        i += 1;
        if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
            i += 1;
        }
        let exp_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == exp_start {
            i = save;
        }
    }
    let base: f64 = s[..i].parse().ok()?;
    if !base.is_finite() {
        return None;
    }
    let rest = s[i..].trim_start();
    if rest.is_empty() {
        return Some(base);
    }
    // Take leading alphabetic suffix token; ignore trailing unit/comment text
    // only if it's a valid unit suffix.
    let suffix_end = rest
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(rest.len());
    let suffix = &rest[..suffix_end];
    let trailing = rest[suffix_end..].trim();
    if !trailing.is_empty() && !spice_case_insensitive {
        let tr_lower = trailing.to_ascii_lowercase();
        let valid_unit_tail = matches!(
            tr_lower.as_str(),
            "f" | "h"
                | "v"
                | "a"
                | "hz"
                | "w"
                | "r"
                | "ohm"
                | "ohms"
                | "s"
                | "vdc"
                | "vac"
                | "adc"
                | "aac"
        );
        if !valid_unit_tail {
            return None;
        }
    }

    let lower = suffix.to_ascii_lowercase();
    let mult = if lower.starts_with("meg") {
        1e6
    } else if spice_case_insensitive && lower.starts_with("mil") {
        25.4e-6
    } else {
        match suffix.as_bytes().first().copied() {
            Some(b't' | b'T') => 1e12,
            Some(b'g' | b'G') => 1e9,
            Some(b'M') => {
                if spice_case_insensitive {
                    1e-3
                } else {
                    1e6
                }
            }
            Some(b'm') => 1e-3,
            Some(b'k' | b'K') => 1e3,
            Some(b'u' | b'U') => 1e-6,
            Some(b'n' | b'N') => 1e-9,
            Some(b'p' | b'P') => 1e-12,
            Some(b'f' | b'F') if !lower.eq("f") => 1e-15,
            // Bare unit names without SI prefix: F, H, V, A, R, Ohm, Hz, W.
            Some(b'f' | b'F') => 1.0, // "10 F" = 10 Farads (use "fF" or "10f" in spice)
            _ if matches!(
                lower.as_str(),
                "r" | "ohm"
                    | "ohms"
                    | "h"
                    | "v"
                    | "a"
                    | "hz"
                    | "w"
                    | "s"
                    | "vdc"
                    | "vac"
                    | "adc"
                    | "aac"
            ) =>
            {
                1.0
            }
            _ if spice_case_insensitive => {
                // In SPICE, unknown trailing alphabetic characters after a number
                // (like `10v` or `5a` or `100ohms`) are ignored as unit labels.
                1.0
            }
            _ => return None,
        }
    };
    // Fix "10f" in SPICE (femto) vs "10 F" in schemd (Farads):
    let mult =
        if (spice_case_insensitive && lower == "f") || (!spice_case_insensitive && suffix == "f") {
            1e-15
        } else {
            mult
        };
    let res = base * mult;
    res.is_finite().then_some(res)
}

/// Check whether a `schemd` source label already contains a SPICE waveform
/// expression such as `SIN(...)`, `PULSE(...)`, `PWL(...)`, `EXP(...)`, or `SFFM(...)`.
#[must_use]
pub fn is_spice_waveform_expr(label: &str) -> bool {
    let upper = label.trim().to_ascii_uppercase();
    [
        "SIN(", "SIN ", "SINE(", "SINE ", "PULSE(", "PULSE ", "PWL(", "PWL ", "EXP(", "EXP ",
        "SFFM(", "SFFM ", "DC ", "AC ",
    ]
    .iter()
    .any(|p| upper.starts_with(p))
}
