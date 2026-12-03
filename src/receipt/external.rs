// SPDX-License-Identifier: AGPL-3.0-or-later
//! Checking a time-stamp token's signature with `openssl` (Patch 14, ADR-0010).
//!
//! Nancy does not implement certificate or signature checking. It would be a second, smaller,
//! less examined copy of something OpenSSL does and the whole world uses. When asked, Nancy
//! runs `openssl ts -verify -digest HASH -in TOKEN -CAfile CA` and reports what that says. The
//! arguments are passed one by one, never through a shell. This is a process on this machine; it
//! does not make a network request.
//!
//! The trust root is the file the person names. Which authority to trust, and where to get its
//! certificate from, is their decision (see `docs/guides/ledger-anchoring.md`).

use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::ledger::Hex32;

/// What to trust when checking a time-stamp token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TsaTrust {
    /// The authority's certificate authority (`-CAfile`).
    pub ca_file: PathBuf,
    /// Intermediate or signer certificates the token does not carry (`-untrusted`).
    pub untrusted: Option<PathBuf>,
}

/// Why the check did not pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExternalError {
    /// `openssl` is not on the path. The token was not checked.
    NotInstalled,
    /// `openssl` could not be started for another reason.
    CouldNotRun(String),
    /// `openssl` ran and said the token does not verify. `reason` is its last relevant line,
    /// reduced to plain printable characters.
    Rejected { reason: String },
}

impl fmt::Display for ExternalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExternalError::NotInstalled => write!(
                f,
                "openssl is not installed, so the signature was not checked (install it, or run \
                 `openssl ts -verify` on another machine)"
            ),
            ExternalError::CouldNotRun(why) => write!(f, "could not run openssl: {why}"),
            ExternalError::Rejected { reason } => {
                write!(f, "openssl does not accept this token: {reason}")
            }
        }
    }
}

impl std::error::Error for ExternalError {}

/// A path as an argument that `openssl` cannot mistake for an option.
fn as_argument(path: &Path) -> std::ffi::OsString {
    if path.to_string_lossy().starts_with('-') {
        Path::new(".").join(path).into_os_string()
    } else {
        path.as_os_str().to_owned()
    }
}

/// Check that `token` is a valid signed time-stamp for `digest`, issued under `trust`.
pub fn verify_tsa_token(
    trust: &TsaTrust,
    digest: &Hex32,
    token: &Path,
) -> Result<(), ExternalError> {
    let mut command = Command::new("openssl");
    command
        .args(["ts", "-verify", "-digest"])
        .arg(digest.to_string())
        .arg("-in")
        .arg(as_argument(token))
        .arg("-CAfile")
        .arg(as_argument(&trust.ca_file));
    if let Some(untrusted) = &trust.untrusted {
        command.arg("-untrusted").arg(as_argument(untrusted));
    }
    let output = command
        .stdin(Stdio::null())
        .output()
        .map_err(|err| match err.kind() {
            std::io::ErrorKind::NotFound => ExternalError::NotInstalled,
            _ => ExternalError::CouldNotRun(err.kind().to_string()),
        })?;
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if output.status.success() && text.lines().any(|line| line.trim() == "Verification: OK") {
        return Ok(());
    }
    Err(ExternalError::Rejected {
        reason: reason_from(&text),
    })
}

/// The most useful line of what `openssl` printed, as plain printable ASCII, at most 160 long.
fn reason_from(text: &str) -> String {
    let line = text
        .lines()
        .find(|line| line.contains("Verify error:"))
        .or_else(|| text.lines().find(|line| line.contains("error:")))
        .or_else(|| text.lines().find(|line| line.contains("FAILED")))
        .unwrap_or("no reason given");
    // openssl prefixes each error with a process id and a code; the words are after "error:".
    let line = line.rsplit("Verify error:").next().unwrap_or(line);
    let line = match line.find("routines:") {
        Some(at) => &line[at + "routines:".len()..],
        None => line,
    };
    line.chars()
        .take(160)
        .map(|c| {
            if c.is_ascii_graphic() || c == ' ' {
                c
            } else {
                '?'
            }
        })
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_that_starts_with_a_dash_cannot_become_an_option() {
        assert_eq!(
            as_argument(Path::new("-CAfile")),
            Path::new("./-CAfile").as_os_str()
        );
        assert_eq!(
            as_argument(Path::new("ca.crt")),
            Path::new("ca.crt").as_os_str()
        );
        assert_eq!(
            as_argument(Path::new("/x/-y")),
            Path::new("/x/-y").as_os_str()
        );
    }

    #[test]
    fn the_reason_is_short_plain_and_free_of_process_ids() {
        let text = "Using configuration from /usr/lib/ssl/openssl.cnf\n\
            40B75D7DE77F0000:error:17800064:time stamp routines:ts_verify_cert:certificate verify \
            error:../crypto/ts/ts_rsp_verify.c:190:Verify error:self-signed certificate in \
            certificate chain\nVerification: FAILED\n";
        assert_eq!(
            reason_from(text),
            "self-signed certificate in certificate chain"
        );
        let text = "40:error:17800067:time stamp routines:ts_check_imprints:message imprint \
            mismatch:../crypto/ts/ts_rsp_verify.c:512:\nVerification: FAILED\n";
        assert!(reason_from(text).starts_with("ts_check_imprints:message imprint mismatch"));
        assert_eq!(reason_from(""), "no reason given");
        assert!(reason_from("\u{1b}[31mFAILED").is_ascii());
    }
}
