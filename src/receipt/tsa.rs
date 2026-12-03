// SPDX-License-Identifier: AGPL-3.0-or-later
//! RFC 3161 time-stamp requests and responses (Patch 14, ADR-0010).
//!
//! A time-stamp authority (TSA) signs "this hash existed by this time". The request carries only
//! the hash. The response is a CMS `SignedData` holding a `TSTInfo`, which repeats the hash and
//! says when.
//!
//! **What this module does.** It builds the request, and it reads a response far enough to say
//! whether the authority granted it, which SHA-256 value it covers and what time it states.
//!
//! **What it does not do.** It does not check the authority's signature, its certificate or the
//! certificate's chain, so it cannot say that the time is the authority's and not someone's
//! forgery. That check needs the authority's certificate and is done with
//! `openssl ts -verify -data FILE -in PROOF -CAfile CA.pem`. Nancy contains no network code
//! (red lines 12 and 13): the request is sent by a person, with a tool such as `curl`.

use std::fmt;

use super::der::{
    self, DerError, Reader, BOOLEAN, CONTEXT_0, GENERALIZED_TIME, INTEGER, NULL, OBJECT_IDENTIFIER,
    OCTET_STRING, SEQUENCE, SET, UTF8_STRING,
};
use crate::ledger::{Hex32, Timestamp};

/// OID 2.16.840.1.101.3.4.2.1, SHA-256 (the content bytes of the OBJECT IDENTIFIER).
const SHA256_OID: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01];
/// OID 1.2.840.113549.1.7.2, CMS `signedData`.
const SIGNED_DATA_OID: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02];
/// OID 1.2.840.113549.1.9.16.1.4, `id-ct-TSTInfo`.
const TST_INFO_OID: &[u8] = &[
    0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x01, 0x04,
];

/// The most of a status text that is shown. It comes from the authority and is not trusted.
const MAX_STATUS_TEXT: usize = 120;

/// A TimeStampReq for `hash`: version 1, SHA-256, no nonce, and `certReq` set so the response
/// carries the authority's certificate. The same hash always gives the same 59 bytes, which are
/// the bytes `openssl ts -query -digest HASH -sha256 -no_nonce -cert` writes (a test pins this).
///
/// No nonce: the request is a pure function of the hash, which keeps it checkable. The response
/// is tied to the hash by the message imprint, and a replayed response can only be an earlier
/// statement that the same hash existed.
pub fn build_request(hash: &Hex32) -> Vec<u8> {
    let algorithm = der::encode(
        SEQUENCE,
        &[
            der::encode(OBJECT_IDENTIFIER, SHA256_OID),
            der::encode(NULL, &[]),
        ]
        .concat(),
    );
    let imprint = der::encode(
        SEQUENCE,
        &[algorithm, der::encode(OCTET_STRING, hash.as_bytes())].concat(),
    );
    der::encode(
        SEQUENCE,
        &[
            der::encode(INTEGER, &[1]),
            imprint,
            der::encode(BOOLEAN, &[0xff]),
        ]
        .concat(),
    )
}

/// What a granted response says. Nothing here has been checked against a signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TsaInfo {
    /// The SHA-256 value the token covers.
    pub digest: Hex32,
    /// The time the token states, in the authority's words (whole seconds, UTC).
    pub gen_time: Timestamp,
    /// The authority granted the request but changed something (status 1).
    pub granted_with_modifications: bool,
}

/// Why a response is not usable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TsaError {
    /// The bytes are not the DER Nancy reads (`what` says which part).
    Malformed { what: &'static str, error: DerError },
    /// The authority said no. `text` is what it wrote, reduced to plain printable characters.
    NotGranted { status: u32, text: String },
    /// A granted response with no token in it.
    NoToken,
    /// The token is not CMS `signedData`.
    NotSignedData,
    /// The signed content is not a `TSTInfo`.
    NotTstInfo,
    /// The token covers something other than a SHA-256 value.
    UnsupportedHash,
    /// The time in the token is not a valid UTC time.
    BadTime,
}

impl fmt::Display for TsaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TsaError::Malformed { what, error } => {
                write!(f, "the time-stamp response ({what}) {error}")
            }
            TsaError::NotGranted { status, text } => {
                write!(
                    f,
                    "the time-stamp authority did not grant the request (status {status}: {})",
                    status_name(*status)
                )?;
                if !text.is_empty() {
                    write!(f, ", and wrote: {text}")?;
                }
                Ok(())
            }
            TsaError::NoToken => write!(f, "the response says granted but holds no token"),
            TsaError::NotSignedData => write!(f, "the token is not a CMS signed-data structure"),
            TsaError::NotTstInfo => write!(f, "the signed content is not a time-stamp record"),
            TsaError::UnsupportedHash => {
                write!(
                    f,
                    "the token does not cover a SHA-256 value, which is all Nancy reads"
                )
            }
            TsaError::BadTime => write!(f, "the time in the token is not a valid UTC time"),
        }
    }
}

impl std::error::Error for TsaError {}

fn status_name(status: u32) -> &'static str {
    match status {
        0 => "granted",
        1 => "granted with modifications",
        2 => "rejection",
        3 => "waiting",
        4 => "revocation warning",
        5 => "revocation notification",
        _ => "unknown",
    }
}

fn malformed(what: &'static str) -> impl Fn(DerError) -> TsaError {
    move |error| TsaError::Malformed { what, error }
}

/// Read a `TimeStampResp` (what a time-stamp authority sends back).
pub fn inspect_response(bytes: &[u8]) -> Result<TsaInfo, TsaError> {
    let mut top = Reader::new(bytes);
    let response = top.expect(SEQUENCE).map_err(malformed("outer structure"))?;
    top.finish().map_err(malformed("outer structure"))?;
    let mut response = Reader::new(response);

    // PKIStatusInfo ::= SEQUENCE { status INTEGER, statusString OPTIONAL, failInfo OPTIONAL }
    let status_info = response
        .expect(SEQUENCE)
        .map_err(malformed("status information"))?;
    let mut status_info = Reader::new(status_info);
    let status = der::small_uint(
        status_info
            .expect(INTEGER)
            .map_err(malformed("status code"))?,
    )
    .map_err(malformed("status code"))?;
    if status > 1 {
        return Err(TsaError::NotGranted {
            status,
            text: status_text(&mut status_info),
        });
    }

    let token = response
        .optional(SEQUENCE)
        .map_err(malformed("token"))?
        .ok_or(TsaError::NoToken)?;

    // ContentInfo ::= SEQUENCE { contentType OID, content [0] EXPLICIT SignedData }
    let mut content_info = Reader::new(token);
    let content_type = content_info
        .expect(OBJECT_IDENTIFIER)
        .map_err(malformed("token type"))?;
    if content_type != SIGNED_DATA_OID {
        return Err(TsaError::NotSignedData);
    }
    let wrapped = content_info
        .expect(CONTEXT_0)
        .map_err(malformed("token content"))?;
    let signed_data = Reader::new(wrapped)
        .expect(SEQUENCE)
        .map_err(malformed("signed data"))?;

    // SignedData ::= SEQUENCE { version, digestAlgorithms SET, encapContentInfo, ... }
    let mut signed_data = Reader::new(signed_data);
    signed_data
        .expect(INTEGER)
        .map_err(malformed("signed data version"))?;
    signed_data
        .expect(SET)
        .map_err(malformed("digest algorithms"))?;
    let encapsulated = signed_data
        .expect(SEQUENCE)
        .map_err(malformed("signed content"))?;

    // EncapsulatedContentInfo ::= SEQUENCE { eContentType OID, eContent [0] EXPLICIT OCTET STRING }
    let mut encapsulated = Reader::new(encapsulated);
    let content_type = encapsulated
        .expect(OBJECT_IDENTIFIER)
        .map_err(malformed("signed content type"))?;
    if content_type != TST_INFO_OID {
        return Err(TsaError::NotTstInfo);
    }
    let explicit = encapsulated
        .expect(CONTEXT_0)
        .map_err(malformed("signed content"))?;
    let tst_info = Reader::new(explicit)
        .expect(OCTET_STRING)
        .map_err(malformed("time-stamp record"))?;

    // TSTInfo ::= SEQUENCE { version, policy OID, messageImprint, serialNumber, genTime, ... }
    let tst_info = Reader::new(tst_info)
        .expect(SEQUENCE)
        .map_err(malformed("time-stamp record"))?;
    let mut tst_info = Reader::new(tst_info);
    tst_info
        .expect(INTEGER)
        .map_err(malformed("record version"))?;
    tst_info
        .expect(OBJECT_IDENTIFIER)
        .map_err(malformed("record policy"))?;
    let imprint = tst_info
        .expect(SEQUENCE)
        .map_err(malformed("message imprint"))?;
    let mut imprint = Reader::new(imprint);
    let algorithm = imprint
        .expect(SEQUENCE)
        .map_err(malformed("hash algorithm"))?;
    let algorithm = Reader::new(algorithm)
        .expect(OBJECT_IDENTIFIER)
        .map_err(malformed("hash algorithm"))?;
    let digest = imprint
        .expect(OCTET_STRING)
        .map_err(malformed("hashed message"))?;
    if algorithm != SHA256_OID {
        return Err(TsaError::UnsupportedHash);
    }
    let digest: [u8; 32] = digest.try_into().map_err(|_| TsaError::UnsupportedHash)?;
    tst_info
        .expect(INTEGER)
        .map_err(malformed("serial number"))?;
    let gen_time = tst_info
        .expect(GENERALIZED_TIME)
        .map_err(malformed("time"))?;

    Ok(TsaInfo {
        digest: Hex32::from_bytes(digest),
        gen_time: parse_generalized_time(gen_time)?,
        granted_with_modifications: status == 1,
    })
}

/// The first text in a status block, as plain printable ASCII and no longer than
/// [`MAX_STATUS_TEXT`]. The text is the authority's, so it is shown only in this reduced form.
fn status_text(status_info: &mut Reader<'_>) -> String {
    let Ok(Some(free_text)) = status_info.optional(SEQUENCE) else {
        return String::new();
    };
    let mut free_text = Reader::new(free_text);
    let Ok(Some(text)) = free_text.optional(UTF8_STRING) else {
        return String::new();
    };
    text.iter()
        .take(MAX_STATUS_TEXT)
        .map(|&byte| {
            if (0x20..0x7f).contains(&byte) {
                char::from(byte)
            } else {
                '?'
            }
        })
        .collect()
}

/// `YYYYMMDDHHMMSSZ`, or with a fraction of a second (`YYYYMMDDHHMMSS.fffZ`), in UTC.
fn parse_generalized_time(raw: &[u8]) -> Result<Timestamp, TsaError> {
    let text = std::str::from_utf8(raw).map_err(|_| TsaError::BadTime)?;
    if !text.is_ascii() || text.len() < 15 || !text.ends_with('Z') {
        return Err(TsaError::BadTime);
    }
    let (digits, rest) = text.split_at(14);
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(TsaError::BadTime);
    }
    let fraction = &rest[..rest.len() - 1];
    let fraction_ok = fraction.is_empty()
        || (fraction.starts_with('.')
            && fraction.len() > 1
            && fraction[1..].bytes().all(|byte| byte.is_ascii_digit()));
    if !fraction_ok {
        return Err(TsaError::BadTime);
    }
    format!(
        "{}-{}-{}T{}:{}:{}Z",
        &digits[0..4],
        &digits[4..6],
        &digits[6..8],
        &digits[8..10],
        &digits[10..12],
        &digits[12..14]
    )
    .parse()
    .map_err(|_| TsaError::BadTime)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generalized_time_accepts_whole_seconds_and_fractions() {
        let whole = parse_generalized_time(b"20261202020841Z").unwrap();
        assert_eq!(whole.to_string(), "2026-12-02T02:08:41Z");
        let fraction = parse_generalized_time(b"20261202020841.123Z").unwrap();
        assert_eq!(fraction, whole);
    }

    #[test]
    fn generalized_time_refuses_everything_else() {
        for bad in [
            &b""[..],
            b"20261202020841",
            b"20261202020841+0100",
            b"20261302020841Z",
            b"20261202250841Z",
            b"2026120202084Z",
            b"20261202020841.Z",
            b"20261202020841,5Z",
            b"2026120202084xZ",
            "20261202020841\u{e9}Z".as_bytes(),
        ] {
            assert_eq!(
                parse_generalized_time(bad),
                Err(TsaError::BadTime),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn a_request_is_a_pure_function_of_the_hash() {
        let hash = Hex32::from_bytes([0x11; 32]);
        assert_eq!(build_request(&hash), build_request(&hash));
        assert_ne!(
            build_request(&hash),
            build_request(&Hex32::from_bytes([0x12; 32]))
        );
        assert_eq!(build_request(&hash).len(), 59);
    }
}
