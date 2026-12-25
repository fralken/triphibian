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
