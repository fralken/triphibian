//! What can be wrong with the file of a vehicle.

use std::fmt;

/// Why a vehicle file was refused.
#[derive(Debug)]
pub enum ConfigError {
    /// Not the expected TOML.
    Parse(toml::de::Error),
    /// A value that makes no physical sense.
    Invalid(&'static str),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(error) => write!(f, "cannot read the vehicle: {error}"),
            Self::Invalid(what) => write!(f, "invalid vehicle: {what}"),
        }
    }
}

impl std::error::Error for ConfigError {}

/// Refuses a file at the first of these rules that does not hold, saying what is wrong.
pub(crate) fn require(rules: &[(bool, &'static str)]) -> Result<(), ConfigError> {
    match rules.iter().find(|(holds, _)| !holds) {
        Some((_, what)) => Err(ConfigError::Invalid(what)),
        None => Ok(()),
    }
}

pub(crate) fn finite(values: &[f64]) -> bool {
    values.iter().all(|v| v.is_finite())
}

/// Finite and above 0, all of them.
pub(crate) fn positive(values: &[f64]) -> bool {
    values.iter().all(|v| v.is_finite() && *v > 0.0)
}

/// Finite and not below 0, all of them.
pub(crate) fn not_negative(values: &[f64]) -> bool {
    values.iter().all(|v| v.is_finite() && *v >= 0.0)
}
