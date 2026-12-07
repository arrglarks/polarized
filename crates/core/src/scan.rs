//! The probe-scanner paste: parsing what the in-game scanner copies to the
//! clipboard, and merging it into the signatures known for a system.

use crate::signature::{ScanGroup, SigId, SignatureGroup};

/// One signature line from a scanner paste.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedSig {
    pub sig_id: SigId,
    pub scan_group: ScanGroup,
    pub group: SignatureGroup,
    pub name: Option<String>,
    /// Signal strength as a percentage, `0.0..=100.0`.
    pub signal_strength: f32,
}

/// The result of parsing a scanner paste.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParsedScan {
    pub sigs: Vec<ParsedSig>,
    pub skipped: Vec<SkippedLine>,
}

/// A line of a paste that couldn't be parsed.
#[derive(Debug, Clone, PartialEq)]
pub struct SkippedLine {
    /// 1-based line number in the paste.
    pub line: usize,
    pub text: String,
    pub reason: String,
}

/// The scanner's strings in one client language. Add a locale by adding an
/// entry to [`LOCALES`]; the parser doesn't change.
struct ScanLocale {
    scan_groups: &'static [(&'static str, ScanGroup)],
    groups: &'static [(&'static str, SignatureGroup)],
}

const ENGLISH: ScanLocale = ScanLocale {
    scan_groups: &[
        ("Cosmic Signature", ScanGroup::CosmicSignature),
        ("Cosmic Anomaly", ScanGroup::CosmicAnomaly),
    ],
    groups: &[
        ("Wormhole", SignatureGroup::Wormhole),
        ("Data Site", SignatureGroup::Data),
        ("Relic Site", SignatureGroup::Relic),
        ("Gas Site", SignatureGroup::Gas),
        ("Combat Site", SignatureGroup::Combat),
        ("Ore Site", SignatureGroup::Ore),
    ],
};

/// Every supported client language. A paste's strings are looked up in all
/// of them.
const LOCALES: &[ScanLocale] = &[ENGLISH];

fn lookup<T: Copy + 'static>(
    text: &str,
    table: impl Fn(&ScanLocale) -> &'static [(&'static str, T)],
) -> Option<T> {
    LOCALES
        .iter()
        .flat_map(table)
        .find(|(s, _)| *s == text)
        .map(|&(_, v)| v)
}

/// Whether `text` looks like a probe-scanner paste.
///
/// Cheap and strict, because the clipboard watcher calls it on everything
/// the user copies: only the first non-blank line is examined, and it must
/// have exactly six tab-separated fields, starting with a sig ID and with a
/// percentage as the fifth. Scan-group and group strings are not checked, so
/// a paste from an unsupported client language still counts as a scan and
/// [`parse_scan`] can say why its lines were skipped.
pub fn looks_like_scanner_paste(text: &str) -> bool {
    let Some(line) = text.lines().find(|l| !l.trim().is_empty()) else {
        return false;
    };
    let line = line.strip_suffix('\r').unwrap_or(line);
    let mut fields = line.split('\t');
    let (Some(id), Some(_), Some(_), Some(_), Some(signal), Some(_), None) = (
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
    ) else {
        return false;
    };
    SigId::parse(id).is_ok() && parse_signal(signal).is_ok()
}

/// Parses a scanner paste. Blank lines are ignored; lines that aren't
/// scanner lines are skipped and reported, never a panic.
pub fn parse_scan(text: &str) -> ParsedScan {
    let mut scan = ParsedScan::default();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if line.trim().is_empty() {
            continue;
        }
        match parse_line(line) {
            Ok(sig) => scan.sigs.push(sig),
            Err(reason) => scan.skipped.push(SkippedLine {
                line: i + 1,
                text: line.to_owned(),
                reason,
            }),
        }
    }
    scan
}

fn parse_line(line: &str) -> Result<ParsedSig, String> {
    let fields: Vec<&str> = line.split('\t').collect();
    let [id, scan_group, group, name, signal, distance] = fields[..] else {
        return Err(format!(
            "expected 6 tab-separated fields, found {}",
            fields.len()
        ));
    };
    let sig_id = SigId::parse(id).map_err(|e| e.to_string())?;
    let scan_group = lookup(scan_group, |l| l.scan_groups)
        .ok_or_else(|| format!("unknown scan group {scan_group:?}"))?;
    let group = match group {
        "" => SignatureGroup::Unknown,
        g => lookup(g, |l| l.groups).ok_or_else(|| format!("unknown group {g:?}"))?,
    };
    let name = (!name.is_empty()).then(|| name.to_owned());
    let signal_strength = parse_signal(signal)?;
    if distance.trim().is_empty() {
        return Err("missing distance".to_owned());
    }
    Ok(ParsedSig {
        sig_id,
        scan_group,
        group,
        name,
        signal_strength,
    })
}

/// Parses `"12.5%"` or `"12,5%"` (a comma decimal separator) to `12.5`.
fn parse_signal(text: &str) -> Result<f32, String> {
    let bad = || format!("signal {text:?} is not a percentage");
    let number = text.trim().strip_suffix('%').ok_or_else(bad)?.trim_end();
    let value: f32 = number.replace(',', ".").parse().map_err(|_| bad())?;
    if (0.0..=100.0).contains(&value) {
        Ok(value)
    } else {
        Err(bad())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = "ABC-123\tCosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t4.21 AU\n\
DEF-456\tCosmic Signature\t\t\t12.5%\t18.04 AU\n\
GHI-789\tCosmic Anomaly\tCombat Site\tSerpentis Hideaway\t100.0%\t2.1 AU";

    fn sig(
        id: &str,
        scan_group: ScanGroup,
        group: SignatureGroup,
        name: Option<&str>,
        signal: f32,
    ) -> ParsedSig {
        ParsedSig {
            sig_id: SigId::parse(id).unwrap(),
            scan_group,
            group,
            name: name.map(str::to_owned),
            signal_strength: signal,
        }
    }

    #[test]
    fn parses_the_example_paste() {
        let scan = parse_scan(EXAMPLE);
        assert_eq!(scan.skipped, vec![]);
        assert_eq!(
            scan.sigs,
            vec![
                sig(
                    "ABC-123",
                    ScanGroup::CosmicSignature,
                    SignatureGroup::Wormhole,
                    Some("Unstable Wormhole"),
                    100.0
                ),
                sig(
                    "DEF-456",
                    ScanGroup::CosmicSignature,
                    SignatureGroup::Unknown,
                    None,
                    12.5
                ),
                sig(
                    "GHI-789",
                    ScanGroup::CosmicAnomaly,
                    SignatureGroup::Combat,
                    Some("Serpentis Hideaway"),
                    100.0
                ),
            ]
        );
    }

    #[test]
    fn accepts_comma_decimals_and_other_distance_units() {
        let scan = parse_scan("DEF-456\tCosmic Signature\t\t\t12,5%\t2 345 km");
        assert_eq!(scan.skipped, vec![]);
        assert_eq!(scan.sigs[0].signal_strength, 12.5);
    }

    #[test]
    fn accepts_crlf_and_trailing_newlines() {
        let crlf = format!("{}\r\n\r\n\n", EXAMPLE.replace('\n', "\r\n"));
        assert_eq!(parse_scan(&crlf), parse_scan(EXAMPLE));
        assert_eq!(parse_scan(&crlf).sigs.len(), 3);
    }

    #[test]
    fn skips_and_reports_malformed_lines() {
        let paste = format!(
            "{EXAMPLE}\nhello world\nXX-1\tCosmic Signature\t\t\t1.0%\t1 AU\n\
             JKL-012\tKosmische Signatur\t\t\t1.0%\t1 AU\n\
             JKL-012\tCosmic Signature\tPlanet\t\t1.0%\t1 AU\n\
             JKL-012\tCosmic Signature\t\t\tstrong\t1 AU\n\
             JKL-012\tCosmic Signature\t\t\t150%\t1 AU\n\
             JKL-012\tCosmic Signature\t\t\t1.0%\t\n\
             JKL-012\tCosmic Signature\t\t\t1.0%\t1 AU\textra"
        );
        let scan = parse_scan(&paste);
        assert_eq!(scan.sigs.len(), 3);
        let lines: Vec<usize> = scan.skipped.iter().map(|s| s.line).collect();
        assert_eq!(lines, vec![4, 5, 6, 7, 8, 9, 10, 11]);
        assert_eq!(scan.skipped[0].text, "hello world");
        assert!(scan.skipped.iter().all(|s| !s.reason.is_empty()));
    }

    #[test]
    fn never_panics_on_odd_input() {
        for text in [
            "",
            "\t",
            "\t\t\t\t\t",
            "%",
            "ÄBC-123\t\t\t\t\t",
            "\u{0}\r\r\n",
            "ABC-123\tCosmic Signature\t\t\t,%\tx",
        ] {
            assert!(parse_scan(text).sigs.is_empty(), "{text:?}");
        }
    }

    #[test]
    fn recognises_scanner_pastes() {
        assert!(looks_like_scanner_paste(EXAMPLE));
        assert!(looks_like_scanner_paste(&format!(
            "\r\n{}\r\n",
            EXAMPLE.replace('\n', "\r\n")
        )));
        assert!(looks_like_scanner_paste(
            "DEF-456\tCosmic Signature\t\t\t12,5%\t18,04 AU"
        ));
    }

    #[test]
    fn ordinary_text_is_not_a_scanner_paste() {
        for text in [
            "",
            "   \n",
            "hello",
            "ABC-123",
            "The wormhole ABC-123 is at 100.0% and 4.21 AU away.",
            "https://example.com/path?q=ABC-123\t100%",
            "https://evemaps.dotlan.net/system/Jita",
            "name\tage\tcity\nBob\t42\tParis",
            "ABC-123\tsomething\telse\there\t100.0%",
            "ABC-123\ta\tb\tc\td\te",
            "Cosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t4.21 AU",
        ] {
            assert!(!looks_like_scanner_paste(text), "{text:?}");
        }
    }
}
