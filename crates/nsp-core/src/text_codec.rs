//! Bytes to text and back, without ever changing what the user did not edit.
//!
//! The rule this module exists to keep: `encode(decode(bytes)) == bytes` for every file
//! that opens as editable. When that can't be promised the decoded text is flagged
//! `lossy`, and the app opens it read only instead of quietly repairing it on save.

use crate::error::{ErrorCode, NspError, NspResult};
use std::borrow::Cow;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEncoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Legacy(&'static encoding_rs::Encoding),
}

impl TextEncoding {
    /// The label shown in the status bar.
    pub fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 BOM",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
            Self::Legacy(e) => e.name(),
        }
    }
}

impl fmt::Display for TextEncoding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineEnding {
    #[default]
    Lf,
    CrLf,
    /// Classic Mac OS.
    Cr,
    /// More than one kind in the same file. The buffer keeps the raw characters, so
    /// saving writes back exactly what was there.
    Mixed,
}

impl LineEnding {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::CrLf => "CRLF",
            Self::Cr => "CR",
            Self::Mixed => "Mixed",
        }
    }

    /// The platform's convention, used for new documents.
    pub const fn native() -> Self {
        if cfg!(windows) { Self::CrLf } else { Self::Lf }
    }

    /// Classifies *decoded text*. Scanning raw bytes would be wrong for UTF-16, where
    /// CRLF is `0D 00 0A 00` and the two bytes are never adjacent.
    pub fn detect(text: &str) -> Self {
        let bytes = text.as_bytes();
        let (mut lf, mut crlf, mut cr) = (false, false, false);
        let mut i = 0;
        while let Some(off) = memchr2(b'\n', b'\r', &bytes[i..]) {
            let at = i + off;
            i = at + 1;
            if bytes[at] == b'\n' {
                lf = true;
            } else if bytes.get(at + 1) == Some(&b'\n') {
                crlf = true;
                i += 1;
            } else {
                cr = true;
            }
            if u8::from(lf) + u8::from(crlf) + u8::from(cr) > 1 {
                return Self::Mixed;
            }
        }
        match (crlf, cr) {
            (true, _) => Self::CrLf,
            (_, true) => Self::Cr,
            _ => Self::Lf,
        }
    }

    /// Text as the editor holds it: `\n` only, unless the file is mixed.
    pub fn to_buffer(self, text: String) -> String {
        match self {
            Self::Lf | Self::Mixed => text,
            Self::CrLf => text.replace("\r\n", "\n"),
            Self::Cr => text.replace('\r', "\n"),
        }
    }

    /// Text as it goes to disk.
    pub fn from_buffer(self, text: &str) -> Cow<'_, str> {
        match self {
            Self::Lf | Self::Mixed => Cow::Borrowed(text),
            Self::CrLf => Cow::Owned(text.replace('\n', "\r\n")),
            Self::Cr => Cow::Owned(text.replace('\n', "\r")),
        }
    }
}

fn memchr2(a: u8, b: u8, hay: &[u8]) -> Option<usize> {
    hay.iter().position(|&c| c == a || c == b)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    pub text: String,
    pub encoding: TextEncoding,
    /// Some bytes had no meaning in this encoding; saving would not restore them.
    pub lossy: bool,
}

const BOM_UTF8: &[u8] = &[0xEF, 0xBB, 0xBF];
const BOM_UTF16LE: &[u8] = &[0xFF, 0xFE];
const BOM_UTF16BE: &[u8] = &[0xFE, 0xFF];

/// Bytes inspected for NUL when deciding whether a file is binary.
const BINARY_SNIFF: usize = 8192;

/// True when the bytes don't look like text. UTF-16 with a byte order mark is full of
/// NUL bytes by construction, so the mark settles the question on its own.
pub fn looks_binary(bytes: &[u8]) -> bool {
    if bytes.starts_with(BOM_UTF16LE) || bytes.starts_with(BOM_UTF16BE) {
        return false;
    }
    bytes[..bytes.len().min(BINARY_SNIFF)].contains(&0)
}

/// Decodes by byte order mark, then strict UTF-8, then a charset guess.
pub fn decode(bytes: Vec<u8>) -> Decoded {
    if let Some(rest) = bytes.strip_prefix(BOM_UTF8) {
        return match std::str::from_utf8(rest) {
            Ok(t) => Decoded {
                text: t.to_owned(),
                encoding: TextEncoding::Utf8Bom,
                lossy: false,
            },
            Err(_) => Decoded {
                text: String::from_utf8_lossy(rest).into_owned(),
                encoding: TextEncoding::Utf8Bom,
                lossy: true,
            },
        };
    }
    if let Some(rest) = bytes.strip_prefix(BOM_UTF16LE) {
        return decode_utf16(rest, TextEncoding::Utf16Le, u16::from_le_bytes);
    }
    if let Some(rest) = bytes.strip_prefix(BOM_UTF16BE) {
        return decode_utf16(rest, TextEncoding::Utf16Be, u16::from_be_bytes);
    }
    let bytes = match String::from_utf8(bytes) {
        Ok(text) => {
            return Decoded {
                text,
                encoding: TextEncoding::Utf8,
                lossy: false,
            };
        }
        Err(e) => e.into_bytes(),
    };

    let mut detector = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
    detector.feed(&bytes, true);
    let guess = detector.guess(None, chardetng::Utf8Detection::Deny);
    let (text, _, had_errors) = guess.decode(&bytes);
    // Decoding without errors is not enough: some legacy encodings map two byte
    // sequences to one character, and saving would then pick the other one.
    let (back, _, unmappable) = guess.encode(&text);
    let exact = !had_errors && !unmappable && back.as_ref() == bytes.as_slice();
    Decoded {
        text: text.into_owned(),
        encoding: TextEncoding::Legacy(guess),
        lossy: !exact,
    }
}

fn decode_utf16(rest: &[u8], encoding: TextEncoding, unit: fn([u8; 2]) -> u16) -> Decoded {
    let (pairs, tail) = rest.as_chunks::<2>();
    let mut lossy = !tail.is_empty();
    let text = char::decode_utf16(pairs.iter().map(|p| unit(*p)))
        .map(|r| {
            r.unwrap_or_else(|_| {
                lossy = true;
                char::REPLACEMENT_CHARACTER
            })
        })
        .collect();
    Decoded {
        text,
        encoding,
        lossy,
    }
}

/// Encodes for disk. Fails, rather than substituting, when a character has no form in
/// the target encoding.
pub fn encode(text: &str, encoding: TextEncoding) -> NspResult<Vec<u8>> {
    Ok(match encoding {
        TextEncoding::Utf8 => text.as_bytes().to_vec(),
        TextEncoding::Utf8Bom => [BOM_UTF8, text.as_bytes()].concat(),
        TextEncoding::Utf16Le => {
            let mut out = Vec::with_capacity(text.len() * 2 + 2);
            out.extend_from_slice(BOM_UTF16LE);
            out.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
            out
        }
        TextEncoding::Utf16Be => {
            let mut out = Vec::with_capacity(text.len() * 2 + 2);
            out.extend_from_slice(BOM_UTF16BE);
            out.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
            out
        }
        TextEncoding::Legacy(enc) => {
            let (bytes, _, unmappable) = enc.encode(text);
            if unmappable {
                return Err(NspError::new(
                    ErrorCode::Encoding,
                    format!(
                        "This document contains characters that can't be saved as {}. Save it as UTF-8 instead.",
                        enc.name()
                    ),
                ));
            }
            bytes.into_owned()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(bytes: &[u8]) -> Decoded {
        let d = decode(bytes.to_vec());
        assert!(!d.lossy, "{bytes:?} should decode exactly");
        let eol = LineEnding::detect(&d.text);
        let buffer = eol.to_buffer(d.text.clone());
        assert_eq!(
            encode(&eol.from_buffer(&buffer), d.encoding).unwrap(),
            bytes
        );
        d
    }

    #[test]
    fn every_encoding_round_trips_byte_for_byte() {
        assert_eq!(round_trip(b"plain\n").encoding, TextEncoding::Utf8);
        assert_eq!(round_trip("héllo".as_bytes()).encoding, TextEncoding::Utf8);
        assert_eq!(
            round_trip(&[BOM_UTF8, "héllo\r\n".as_bytes()].concat()).encoding,
            TextEncoding::Utf8Bom
        );
        for enc in [TextEncoding::Utf16Le, TextEncoding::Utf16Be] {
            let bytes = encode("a\r\nb 😀 আমি\r\n", enc).unwrap();
            assert_eq!(round_trip(&bytes).encoding, enc);
        }
        let legacy = round_trip(b"caf\xE9 cr\xE8me br\xFBl\xE9e\r\n");
        assert_eq!(legacy.text, "café crème brûlée\r\n");
    }

    #[test]
    fn classifies_line_endings() {
        assert_eq!(LineEnding::detect("no newline"), LineEnding::Lf);
        assert_eq!(LineEnding::detect("a\nb\n"), LineEnding::Lf);
        assert_eq!(LineEnding::detect("a\r\nb\r\n"), LineEnding::CrLf);
        assert_eq!(LineEnding::detect("a\rb\r"), LineEnding::Cr);
        assert_eq!(LineEnding::detect("a\r\nb\n"), LineEnding::Mixed);
        assert_eq!(LineEnding::detect("a\r\nb\rc\r\n"), LineEnding::Mixed);
    }

    /// Regression from v1: one stray CRLF turned the whole file into CRLF on save.
    #[test]
    fn mixed_line_endings_survive() {
        round_trip(b"a\r\nb\nc\rd\r\n");
        round_trip(b"a\r\r\nb\r\n");
    }

    /// Regression from v1: malformed UTF-16 and UTF-8 were silently replaced.
    #[test]
    fn damaged_text_is_flagged() {
        assert!(
            decode(vec![0xFF, 0xFE, 0x41, 0x00, 0x42]).lossy,
            "odd length"
        );
        assert!(
            decode(vec![0xFF, 0xFE, 0x00, 0xD8, 0x41, 0x00]).lossy,
            "lone surrogate"
        );
        assert!(
            decode(vec![0xEF, 0xBB, 0xBF, b'a', 0xFF]).lossy,
            "bad UTF-8 after a mark"
        );
    }

    #[test]
    fn unmappable_characters_are_refused() {
        let e = encode("smile 😀", TextEncoding::Legacy(encoding_rs::WINDOWS_1252)).unwrap_err();
        assert_eq!(e.code, ErrorCode::Encoding);
    }

    #[test]
    fn binary_sniffing_allows_utf16() {
        assert!(looks_binary(&[1, 2, 0, 3]));
        assert!(!looks_binary(&[0xFF, 0xFE, 0x41, 0x00]));
        assert!(!looks_binary(b"text"));
    }
}
