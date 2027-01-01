//! Un numéro de version.

use std::fmt;
use std::str::FromStr;

/// Trois nombres, comme `0.1.0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl FromStr for Version {
    type Err = NotAVersion;

    fn from_str(text: &str) -> Result<Self, NotAVersion> {
        let mut parts = text.split('.').map(|part| {
            let is_plain = !part.is_empty() && part.bytes().all(|one| one.is_ascii_digit());
            is_plain.then(|| part.parse().ok()).flatten().ok_or(NotAVersion)
        });
        let mut next = || parts.next().unwrap_or(Err(NotAVersion));
        let version = Self(next()?, next()?, next()?);
        if parts.next().is_some() {
            return Err(NotAVersion);
        }
        Ok(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// Ce n'est pas un numéro de version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotAVersion;

impl fmt::Display for NotAVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ce n'est pas un numéro de version")
    }
}

impl std::error::Error for NotAVersion {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_version_se_lit_et_se_compare() {
        let read = |text: &str| text.parse::<Version>();
        assert_eq!(read("0.10.2"), Ok(Version(0, 10, 2)));
        assert!(read("0.10.0").unwrap() > read("0.9.9").unwrap());
        for text in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "1.2.+3",
            "1.2.3-essai",
            "1..3",
            "9999999999.0.0",
        ] {
            assert!(read(text).is_err(), "{text}");
        }
    }
}
