//! Cloud request signing, sans-IO (ADR-0192 §1). The grid (SES mail, FCM push, early access) and the sandbox
//! providers (AWS, Google) sign their requests here, so the code lives once and outside `apps/` (a plugin can't
//! depend on an app). Nothing here reads a clock or opens a socket: the caller passes the time and sends the request.
//!
//! - [`sigv4`]: AWS Signature Version 4 for any service.
//! - [`google`]: a Google service account's key and its RFC 7523 JWT assertion.
//! - [`env`]: the variable names a user may give a sandbox (wisp's own are refused).

pub mod env;
pub mod google;
pub mod sigv4;

/// What signing refuses, said so the user can fix it.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    /// The input isn't what it should be (a URL, a key): the text says what.
    #[error("{0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Lowercase hex.
pub fn hex(b: &[u8]) -> String {
    use std::fmt::Write as _;
    b.iter().fold(String::with_capacity(b.len() * 2), |mut s, x| {
        let _ = write!(s, "{x:02x}");
        s
    })
}

/// Base64url without padding (JWT segments).
pub fn b64u(b: impl AsRef<[u8]>) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

/// `YYYYMMDDTHHMMSSZ` (UTC) for a unix time in ms: `x-amz-date`'s form.
pub fn amz_date(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let (y, m, d) = civil(days);
    format!("{y:04}{m:02}{d:02}T{:02}{:02}{:02}Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// Days since 1970-01-01 as (year, month, day): Howard Hinnant's `civil_from_days`.
fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amz_date_reads_utc() {
        assert_eq!(amz_date(0), "19700101T000000Z");
        // 2015-08-30T12:36:00Z, AWS's test suite's date
        assert_eq!(amz_date(1_440_938_160_000), "20150830T123600Z");
        assert_eq!(amz_date(951_782_400_000), "20000229T000000Z", "a leap day");
        assert_eq!(amz_date(1_798_761_599_999), "20261231T235959Z");
        assert_eq!(hex(&[0, 255, 16]), "00ff10");
        assert_eq!(b64u([0xfb, 0xff]), "-_8");
    }
}
