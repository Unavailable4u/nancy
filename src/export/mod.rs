// SPDX-License-Identifier: AGPL-3.0-or-later
//! Export of public case records to the OECD common reporting framework (Patch 19, ADR-0015).
//!
//! * [`sheet`]: the values a person must write, because the case record does not hold them.
//! * [`mapping`]: how each of the framework's criteria is filled.
//! * [`record`]: builds one record, or says what blocks it, and checks a record against the
//!   local copy of the field list.
//! * [`approval`]: a person's approval of one exact record, committed to in a ledger.
//!
//! **Only public case records are read** (`cases/public`). Nothing here opens a promoted record,
//! a payload store or a key store, so a reporter-derived record cannot be exported. Nancy sends
//! nothing: the output is a file, and a person decides what to do with it.
//!
//! ISO/IEC 25870 is not published, so there is no exporter for it.

pub mod approval;
pub mod commands;
pub mod mapping;
pub mod record;
pub mod sheet;

/// Where the export mapping, the sheets and the submitter file live.
pub const DEFAULT_PATH: &str = "export/oecd";
