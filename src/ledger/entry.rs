// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ledger entries: the fixed fields, their validated types, and the hashes (ADR-0003).
//!
//! An entry holds only commitments and metadata. There is no field that can carry a name, a
//! contact, a receipt or free text, and every field is a type that checks itself on construction,
//! so an entry that breaks the format cannot be built (red lines 2, 3 and 9).

use std::fmt;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use super::canonical::{canonical, CanonError};

/// The format version written to every entry.
pub const FORMAT_VERSION: u64 = 1;

/// Domain separator for `entry_hash`.
pub const LEDGER_DOMAIN: &[u8] = b"nancy:ledger:v1\n";

/// Domain separator for `payload_commitment`.
pub const COMMIT_DOMAIN: &[u8] = b"nancy:commit:v1\n";

/// Length of the random salt behind a payload commitment, in bytes.
pub const SALT_LEN: usize = 32;

/// Every field name, in the order of the ADR. The file stores them sorted (canonical form).
pub const FIELDS: [&str; 9] = [
    "v",
    "seq",
    "ts",
    "case_id",
    "event_type",
    "actor_role",
    "payload_commitment",
    "prev_hash",
    "entry_hash",
];

/// Why a field value, or a whole entry, is not acceptable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryError {
    /// The entry does not have exactly the nine fields.
    WrongFields,
    UnsupportedVersion,
    BadSeq,
    BadTimestamp,
    BadCaseId,
    BadEventType,
    BadActorRole,
    /// A hash field that is not 64 lowercase hex characters.
    BadHash,
    /// `ledger_initialised` is written only by `Ledger::init`.
    ReservedEvent,
    Canon(CanonError),
}

impl fmt::Display for EntryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EntryError::WrongFields => write!(f, "wrong set of fields"),
            EntryError::UnsupportedVersion => write!(f, "unsupported version"),
            EntryError::BadSeq => write!(f, "seq is not a non-negative integer"),
            EntryError::BadTimestamp => {
                write!(
                    f,
                    "timestamp is not a valid UTC time like 2026-12-01T09:30:00Z"
                )
            }
            EntryError::BadCaseId => write!(f, "case_id is not a lowercase UUID version 4"),
            EntryError::BadEventType => write!(f, "bad event type"),
            EntryError::BadActorRole => write!(f, "bad actor role"),
            EntryError::BadHash => {
                write!(f, "hash field is not 64 lowercase hex characters")
            }
            EntryError::ReservedEvent => {
                write!(
                    f,
                    "ledger_initialised is written only when the ledger is created"
                )
            }
            EntryError::Canon(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for EntryError {}

impl From<CanonError> for EntryError {
    fn from(err: CanonError) -> Self {
        EntryError::Canon(err)
    }
}

// ---------------------------------------------------------------------------------------------
// Event types and actor roles
// ---------------------------------------------------------------------------------------------

/// What happened. Modelled as an enum so an invalid value cannot be constructed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EventType {
    /// The genesis entry. Only `Ledger::init` writes it.
    LedgerInitialised,
    Reported,
    Triaged,
    Promoted,
    LegalRouteChosen,
    RequestSent,
    ResponseReceived,
    OrderIssued,
    AttestationReceived,
    ChallengeRun,
    RecordShredded,
    Closed,
    /// A person approved one export of one public record (Patch 19, ADR-0015). Not a step of a
    /// case's lifecycle.
    ExportApproved,
}

impl EventType {
    /// Every event type, genesis first.
    pub const ALL: [EventType; 13] = [
        EventType::LedgerInitialised,
        EventType::Reported,
        EventType::Triaged,
        EventType::Promoted,
        EventType::LegalRouteChosen,
        EventType::RequestSent,
        EventType::ResponseReceived,
        EventType::OrderIssued,
        EventType::AttestationReceived,
        EventType::ChallengeRun,
        EventType::RecordShredded,
        EventType::Closed,
        EventType::ExportApproved,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            EventType::LedgerInitialised => "ledger_initialised",
            EventType::Reported => "reported",
            EventType::Triaged => "triaged",
            EventType::Promoted => "promoted",
            EventType::LegalRouteChosen => "legal_route_chosen",
            EventType::RequestSent => "request_sent",
            EventType::ResponseReceived => "response_received",
            EventType::OrderIssued => "order_issued",
            EventType::AttestationReceived => "attestation_received",
            EventType::ChallengeRun => "challenge_run",
            EventType::RecordShredded => "record_shredded",
            EventType::Closed => "closed",
            EventType::ExportApproved => "export_approved",
        }
    }
}

impl fmt::Display for EventType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for EventType {
    type Err = EntryError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        EventType::ALL
            .into_iter()
            .find(|event| event.as_str() == text)
            .ok_or(EntryError::BadEventType)
    }
}

/// Who acted, as a role and never a name. The role-to-person list lives outside Nancy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActorRole {
    Recipient,
    Custodian,
    Lawyer,
    Maintainer,
    System,
}

impl ActorRole {
    pub const ALL: [ActorRole; 5] = [
        ActorRole::Recipient,
        ActorRole::Custodian,
        ActorRole::Lawyer,
        ActorRole::Maintainer,
        ActorRole::System,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ActorRole::Recipient => "recipient",
            ActorRole::Custodian => "custodian",
            ActorRole::Lawyer => "lawyer",
            ActorRole::Maintainer => "maintainer",
            ActorRole::System => "system",
        }
    }
}

impl fmt::Display for ActorRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ActorRole {
    type Err = EntryError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        ActorRole::ALL
            .into_iter()
            .find(|role| role.as_str() == text)
            .ok_or(EntryError::BadActorRole)
    }
}

// ---------------------------------------------------------------------------------------------
// Case id
// ---------------------------------------------------------------------------------------------

/// An opaque case identifier: a random UUID version 4, written as 36 lowercase characters.
///
/// There is deliberately no constructor from arbitrary bytes. [`CaseId::random`] is the only way
/// to make a new one, so a new id cannot be derived from an intake receipt, a report id or
/// anything else (red line 9). [`FromStr`] reads an id that already exists and checks its shape;
/// a shape check cannot prove an id was random, so that part stays a review item.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct CaseId([u8; 16]);

impl CaseId {
    /// A new identifier from the operating system's random source.
    pub fn random() -> Result<CaseId, getrandom::Error> {
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes)?;
        bytes[6] = (bytes[6] & 0x0f) | 0x40; // version 4
        bytes[8] = (bytes[8] & 0x3f) | 0x80; // variant 10xx
        Ok(CaseId(bytes))
    }
}

impl fmt::Display for CaseId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, byte) in self.0.iter().enumerate() {
            if matches!(index, 4 | 6 | 8 | 10) {
                f.write_str("-")?;
            }
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

// Not derived: an id is an opaque value, and `{:?}` should not look like a data structure.
impl fmt::Debug for CaseId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CaseId({self})")
    }
}

impl FromStr for CaseId {
    type Err = EntryError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let raw = text.as_bytes();
        if raw.len() != 36 {
            return Err(EntryError::BadCaseId);
        }
        let mut bytes = [0u8; 16];
        let mut nibbles = 0usize;
        for (index, &ch) in raw.iter().enumerate() {
            if matches!(index, 8 | 13 | 18 | 23) {
                if ch != b'-' {
                    return Err(EntryError::BadCaseId);
                }
                continue;
            }
            let value = lower_hex_value(ch).ok_or(EntryError::BadCaseId)?;
            if nibbles.is_multiple_of(2) {
                bytes[nibbles / 2] = value << 4;
            } else {
                bytes[nibbles / 2] |= value;
            }
            nibbles += 1;
        }
        let version_ok = bytes[6] >> 4 == 4;
        let variant_ok = bytes[8] >> 6 == 0b10;
        if !(version_ok && variant_ok) {
            return Err(EntryError::BadCaseId);
        }
        Ok(CaseId(bytes))
    }
}

fn lower_hex_value(ch: u8) -> Option<u8> {
    match ch {
        b'0'..=b'9' => Some(ch - b'0'),
        b'a'..=b'f' => Some(ch - b'a' + 10),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------
// Hash values
// ---------------------------------------------------------------------------------------------

/// A SHA-256 value: 32 bytes, written as 64 lowercase hex characters.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Hex32([u8; 32]);

impl Hex32 {
    /// The all-zero value (genesis `prev_hash`, genesis commitment).
    pub const ZERO: Hex32 = Hex32([0u8; 32]);

    pub fn from_bytes(bytes: [u8; 32]) -> Hex32 {
        Hex32(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Display for Hex32 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in &self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for Hex32 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Hex32({self})")
    }
}

impl FromStr for Hex32 {
    type Err = EntryError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let raw = text.as_bytes();
        if raw.len() != 64 {
            return Err(EntryError::BadHash);
        }
        let mut bytes = [0u8; 32];
        // 64 bytes, checked above, so there is no remainder.
        let (pairs, _) = raw.as_chunks::<2>();
        for (index, pair) in pairs.iter().enumerate() {
            let high = lower_hex_value(pair[0]).ok_or(EntryError::BadHash)?;
            let low = lower_hex_value(pair[1]).ok_or(EntryError::BadHash)?;
            bytes[index] = (high << 4) | low;
        }
        Ok(Hex32(bytes))
    }
}

// ---------------------------------------------------------------------------------------------
// Timestamps
// ---------------------------------------------------------------------------------------------

/// A UTC time with whole-second precision, written as `YYYY-MM-DDTHH:MM:SSZ` (RFC 3339).
/// Years 0000 to 9999; no leap seconds, no offsets, no fractions.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp {
    unix_seconds: i64,
}

const SECONDS_PER_DAY: i64 = 86_400;
/// 0000-01-01T00:00:00Z and 9999-12-31T23:59:59Z as Unix seconds.
const MIN_UNIX: i64 = -62_167_219_200;
const MAX_UNIX: i64 = 253_402_300_799;

impl Timestamp {
    /// The current time. Fails only if the clock is outside years 0000 to 9999.
    pub fn now() -> Result<Timestamp, EntryError> {
        let seconds = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(after) => i64::try_from(after.as_secs()).map_err(|_| EntryError::BadTimestamp)?,
            Err(_) => return Err(EntryError::BadTimestamp),
        };
        Timestamp::from_unix(seconds)
    }

    pub fn from_unix(unix_seconds: i64) -> Result<Timestamp, EntryError> {
        if (MIN_UNIX..=MAX_UNIX).contains(&unix_seconds) {
            Ok(Timestamp { unix_seconds })
        } else {
            Err(EntryError::BadTimestamp)
        }
    }

    pub fn unix_seconds(self) -> i64 {
        self.unix_seconds
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let days = self.unix_seconds.div_euclid(SECONDS_PER_DAY);
        let rest = self.unix_seconds.rem_euclid(SECONDS_PER_DAY);
        let (year, month, day) = civil_from_days(days);
        write!(
            f,
            "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
            rest / 3600,
            rest % 3600 / 60,
            rest % 60
        )
    }
}

impl fmt::Debug for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Timestamp({self})")
    }
}

impl FromStr for Timestamp {
    type Err = EntryError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let raw = text.as_bytes();
        let shape = b"dddd-dd-ddTdd:dd:ddZ";
        if raw.len() != shape.len() {
            return Err(EntryError::BadTimestamp);
        }
        for (&ch, &want) in raw.iter().zip(shape) {
            let ok = if want == b'd' {
                ch.is_ascii_digit()
            } else {
                ch == want
            };
            if !ok {
                return Err(EntryError::BadTimestamp);
            }
        }
        let number = |from: usize, to: usize| -> i64 {
            raw[from..to]
                .iter()
                .fold(0i64, |acc, d| acc * 10 + i64::from(d - b'0'))
        };
        let (year, month, day) = (number(0, 4), number(5, 7), number(8, 10));
        let (hour, minute, second) = (number(11, 13), number(14, 16), number(17, 19));
        if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
            return Err(EntryError::BadTimestamp);
        }
        if hour > 23 || minute > 59 || second > 59 {
            return Err(EntryError::BadTimestamp);
        }
        let unix = days_from_civil(year, month, day) * SECONDS_PER_DAY
            + hour * 3600
            + minute * 60
            + second;
        Timestamp::from_unix(unix)
    }
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if is_leap_year(year) => 29,
        _ => 28,
    }
}

/// Days since 1970-01-01 for a proleptic Gregorian date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let year_of_era = y - era * 400;
    let month_index = (month + 9) % 12; // March = 0
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The inverse of [`days_from_civil`].
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

// ---------------------------------------------------------------------------------------------
// Entries
// ---------------------------------------------------------------------------------------------

/// One ledger entry, with every field validated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub seq: u64,
    pub ts: Timestamp,
    pub case_id: CaseId,
    pub event_type: EventType,
    pub actor_role: ActorRole,
    pub payload_commitment: Hex32,
    pub prev_hash: Hex32,
    pub entry_hash: Hex32,
}

impl Entry {
    /// Build an entry and compute its `entry_hash`.
    pub fn new(
        seq: u64,
        ts: Timestamp,
        case_id: CaseId,
        event_type: EventType,
        actor_role: ActorRole,
        payload_commitment: Hex32,
        prev_hash: Hex32,
    ) -> Result<Entry, EntryError> {
        let mut entry = Entry {
            seq,
            ts,
            case_id,
            event_type,
            actor_role,
            payload_commitment,
            prev_hash,
            entry_hash: Hex32::ZERO,
        };
        entry.entry_hash = entry_hash_of_body(&entry.body_value())?;
        Ok(entry)
    }

    /// The genesis entry. `ledger_id` is a fresh random id that names the ledger itself; the
    /// commitment is all zeros because there is no payload.
    pub fn genesis(ts: Timestamp, ledger_id: CaseId) -> Result<Entry, EntryError> {
        Entry::new(
            0,
            ts,
            ledger_id,
            EventType::LedgerInitialised,
            ActorRole::System,
            Hex32::ZERO,
            Hex32::ZERO,
        )
    }

    /// The entry without `entry_hash`: what `entry_hash` is computed over.
    fn body_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("v".into(), Value::from(FORMAT_VERSION));
        map.insert("seq".into(), Value::from(self.seq));
        map.insert("ts".into(), Value::from(self.ts.to_string()));
        map.insert("case_id".into(), Value::from(self.case_id.to_string()));
        map.insert("event_type".into(), Value::from(self.event_type.as_str()));
        map.insert("actor_role".into(), Value::from(self.actor_role.as_str()));
        map.insert(
            "payload_commitment".into(),
            Value::from(self.payload_commitment.to_string()),
        );
        map.insert("prev_hash".into(), Value::from(self.prev_hash.to_string()));
        Value::Object(map)
    }

    /// The whole entry, including `entry_hash`, as a JSON value.
    pub fn to_value(&self) -> Value {
        let mut value = self.body_value();
        if let Value::Object(map) = &mut value {
            map.insert(
                "entry_hash".into(),
                Value::from(self.entry_hash.to_string()),
            );
        }
        value
    }

    /// The line as stored on disk: `canonical(entry)` followed by one `\n`.
    pub fn to_line(&self) -> Result<Vec<u8>, EntryError> {
        let mut line = canonical(&self.to_value())?;
        line.push(b'\n');
        Ok(line)
    }

    /// Recompute `entry_hash` from the other fields.
    pub fn recompute_hash(&self) -> Result<Hex32, EntryError> {
        entry_hash_of_body(&self.body_value())
    }

    /// Read an entry from a parsed JSON value, checking the field set and every field's type.
    /// Does not check the hash or the chain; the verifier does.
    pub fn from_value(value: &Value) -> Result<Entry, EntryError> {
        let map = value.as_object().ok_or(EntryError::WrongFields)?;
        if map.len() != FIELDS.len() || FIELDS.iter().any(|name| !map.contains_key(*name)) {
            return Err(EntryError::WrongFields);
        }
        if map["v"].as_u64() != Some(FORMAT_VERSION) {
            return Err(EntryError::UnsupportedVersion);
        }
        let seq = map["seq"].as_u64().ok_or(EntryError::BadSeq)?;
        let text = |name: &str, err: EntryError| map[name].as_str().ok_or(err);
        Ok(Entry {
            seq,
            ts: text("ts", EntryError::BadTimestamp)?.parse()?,
            case_id: text("case_id", EntryError::BadCaseId)?.parse()?,
            event_type: text("event_type", EntryError::BadEventType)?.parse()?,
            actor_role: text("actor_role", EntryError::BadActorRole)?.parse()?,
            payload_commitment: text("payload_commitment", EntryError::BadHash)?.parse()?,
            prev_hash: text("prev_hash", EntryError::BadHash)?.parse()?,
            entry_hash: text("entry_hash", EntryError::BadHash)?.parse()?,
        })
    }
}

/// `SHA-256("nancy:ledger:v1\n" || canonical(body))`, where `body` is an entry without
/// `entry_hash`. Public so tests can build entries that are well formed but wrong in some other
/// way (a time that goes backwards, say) and still carry a correct hash.
pub fn entry_hash_of_body(body: &Value) -> Result<Hex32, EntryError> {
    let bytes = canonical(body)?;
    let mut hasher = Sha256::new();
    hasher.update(LEDGER_DOMAIN);
    hasher.update(&bytes);
    Ok(Hex32(hasher.finalize().into()))
}

/// `SHA-256("nancy:commit:v1\n" || salt || canonical(payload))`.
///
/// Use a fresh random salt for every record. With one shared salt, two records with the same
/// payload would show the same commitment, and a guesser who can try likely payloads could test
/// them against it. Keeping the salt is what lets the holder open the commitment later, and
/// destroying it (Patch 07) is what makes the commitment useless afterwards.
pub fn payload_commitment(salt: &[u8; SALT_LEN], payload: &Value) -> Result<Hex32, CanonError> {
    let bytes = canonical(payload)?;
    let mut hasher = Sha256::new();
    hasher.update(COMMIT_DOMAIN);
    hasher.update(salt);
    hasher.update(&bytes);
    Ok(Hex32(hasher.finalize().into()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn timestamps_round_trip_and_match_known_values() {
        let cases = [
            (0, "1970-01-01T00:00:00Z"),
            (951_782_400, "2000-02-29T00:00:00Z"),
            (1_785_573_000, "2026-08-01T08:30:00Z"),
            (MIN_UNIX, "0000-01-01T00:00:00Z"),
            (MAX_UNIX, "9999-12-31T23:59:59Z"),
        ];
        for (unix, text) in cases {
            let ts = Timestamp::from_unix(unix).unwrap();
            assert_eq!(ts.to_string(), text);
            assert_eq!(text.parse::<Timestamp>().unwrap(), ts);
        }
    }

    #[test]
    fn every_day_from_year_0000_to_9999_round_trips() {
        for days in (MIN_UNIX / SECONDS_PER_DAY)..=(MAX_UNIX / SECONDS_PER_DAY) {
            let (y, m, d) = civil_from_days(days);
            assert!((0..=9999).contains(&y), "year {y}");
            assert!(d >= 1 && d <= days_in_month(y, m), "{y}-{m}-{d}");
            assert_eq!(days_from_civil(y, m, d), days);
        }
    }

    #[test]
    fn rejects_impossible_timestamps() {
        for text in [
            "2026-02-29T00:00:00Z", // 2026 is not a leap year
            "2026-13-01T00:00:00Z",
            "2026-00-10T00:00:00Z",
            "2026-04-31T00:00:00Z",
            "2026-01-01T24:00:00Z",
            "2026-01-01T00:60:00Z",
            "2026-01-01T00:00:60Z", // no leap seconds
            "2026-01-01T00:00:00+00:00",
            "2026-01-01 00:00:00Z",
            "2026-01-01T00:00:00z",
            "2026-01-01T00:00:00.5Z",
            "26-01-01T00:00:00Z",
            "",
        ] {
            assert_eq!(
                text.parse::<Timestamp>(),
                Err(EntryError::BadTimestamp),
                "{text}"
            );
        }
    }

    #[test]
    fn case_id_shape_is_checked() {
        let id = CaseId::random().unwrap();
        let text = id.to_string();
        assert_eq!(text.parse::<CaseId>().unwrap(), id);
        assert_eq!(text.len(), 36);
        assert_eq!(&text[14..15], "4");
        assert!("89ab".contains(&text[19..20]));
        for bad in [
            "00000000-0000-0000-0000-000000000000", // nil UUID
            "6ba7b810-9dad-11d1-80b4-00c04fd430c8", // version 1
            "9F2C1B7A-3D4E-4A5B-8C6D-7E8F9A0B1C2D", // uppercase
            "9f2c1b7a3d4e4a5b8c6d7e8f9a0b1c2d",     // no hyphens
            "9f2c1b7a-3d4e-4a5b-cc6d-7e8f9a0b1c2d", // wrong variant
            "",
        ] {
            assert_eq!(bad.parse::<CaseId>(), Err(EntryError::BadCaseId), "{bad}");
        }
    }

    #[test]
    fn random_ids_differ() {
        assert_ne!(CaseId::random().unwrap(), CaseId::random().unwrap());
    }

    #[test]
    fn hex_is_lowercase_and_64_long() {
        let text = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
        assert_eq!(text.parse::<Hex32>().unwrap().to_string(), text);
        assert!(text.to_uppercase().parse::<Hex32>().is_err());
        assert!(text[1..].parse::<Hex32>().is_err());
        assert!(format!("{text}0").parse::<Hex32>().is_err());
    }

    #[test]
    fn event_and_role_names_round_trip() {
        for event in EventType::ALL {
            assert_eq!(event.as_str().parse::<EventType>().unwrap(), event);
        }
        for role in ActorRole::ALL {
            assert_eq!(role.as_str().parse::<ActorRole>().unwrap(), role);
        }
        assert!("Reported".parse::<EventType>().is_err());
        assert!("alice".parse::<ActorRole>().is_err());
    }

    #[test]
    fn entry_round_trips_through_its_line() {
        let ts = "2026-12-01T09:30:00Z".parse().unwrap();
        let entry = Entry::genesis(ts, CaseId::random().unwrap()).unwrap();
        let line = entry.to_line().unwrap();
        assert_eq!(line.last(), Some(&b'\n'));
        let parsed: Value = serde_json::from_slice(&line).unwrap();
        assert_eq!(Entry::from_value(&parsed).unwrap(), entry);
        assert_eq!(entry.recompute_hash().unwrap(), entry.entry_hash);
    }

    #[test]
    fn from_value_rejects_extra_and_missing_fields() {
        let ts = "2026-12-01T09:30:00Z".parse().unwrap();
        let entry = Entry::genesis(ts, CaseId::random().unwrap()).unwrap();

        let mut extra = entry.to_value();
        extra["note"] = json!("free text");
        assert_eq!(Entry::from_value(&extra), Err(EntryError::WrongFields));

        let mut missing = entry.to_value();
        missing.as_object_mut().unwrap().remove("actor_role");
        assert_eq!(Entry::from_value(&missing), Err(EntryError::WrongFields));
    }

    #[test]
    fn commitments_depend_on_salt_and_payload() {
        let payload = json!({"decision": "route-a", "n": 1});
        let a = payload_commitment(&[1u8; SALT_LEN], &payload).unwrap();
        let b = payload_commitment(&[2u8; SALT_LEN], &payload).unwrap();
        let c = payload_commitment(&[1u8; SALT_LEN], &json!({"decision": "route-b"})).unwrap();
        assert_ne!(a, b);
        assert_ne!(a, c);
        assert_eq!(
            a,
            payload_commitment(&[1u8; SALT_LEN], &json!({"n": 1, "decision": "route-a"})).unwrap()
        );
    }

    #[test]
    fn commitment_refuses_floats() {
        let payload: Value = serde_json::from_str(r#"{"score": 0.5}"#).unwrap();
        assert_eq!(
            payload_commitment(&[0u8; SALT_LEN], &payload),
            Err(CanonError::Float)
        );
    }
}
