use std::fmt;

use serde::{Deserialize, Serialize};

/// HTTP request header carrying the API visibility tier (`public` or `internal`).
pub const API_AUDIENCE_HEADER: &str = "x-api-audience";

/// Visibility tier of an API caller, derived fail-closed from [`API_AUDIENCE_HEADER`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ApiAudience {
    /// Default external caller with internal-only routes and fields hidden.
    #[default]
    Public,
    /// Trusted internal service-to-service caller.
    Internal,
}

impl ApiAudience {
    /// Parses the `x-api-audience` header fail-closed: only the exact value `"internal"`
    /// unlocks internal routes and internal-only response fields.
    ///
    /// # Examples
    ///
    /// ```
    /// use service_api_contracts::ApiAudience;
    ///
    /// assert_eq!(ApiAudience::from_header(Some("internal")), ApiAudience::Internal);
    /// assert_eq!(ApiAudience::from_header(Some("INTERNAL")), ApiAudience::Public);
    /// assert_eq!(ApiAudience::from_header(Some("admin")), ApiAudience::Public);
    /// assert_eq!(ApiAudience::from_header(None), ApiAudience::Public);
    /// ```
    #[must_use]
    pub fn from_header(value: Option<&str>) -> Self {
        match value {
            Some("internal") => Self::Internal,
            _ => Self::Public,
        }
    }

    /// Returns `true` if this audience grants access to internal-only routes and fields.
    #[must_use]
    pub const fn is_internal(self) -> bool {
        matches!(self, Self::Internal)
    }

    /// Returns the canonical lowercase header representation (`"public"` or `"internal"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Internal => "internal",
        }
    }
}

impl AsRef<str> for ApiAudience {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for ApiAudience {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::ApiAudience;

    mod from_header {
        use super::ApiAudience;

        #[test]
        fn returns_internal_for_exact_lowercase_internal() {
            assert_eq!(ApiAudience::from_header(Some("internal")), ApiAudience::Internal);
        }

        #[test]
        fn fails_closed_to_public_for_unknown_or_missing_values() {
            assert_eq!(ApiAudience::from_header(None), ApiAudience::Public);
            assert_eq!(ApiAudience::from_header(Some("")), ApiAudience::Public);
            assert_eq!(ApiAudience::from_header(Some("Internal")), ApiAudience::Public);
            assert_eq!(ApiAudience::from_header(Some("admin")), ApiAudience::Public);
        }
    }

    #[test]
    fn display_matches_canonical_str() {
        assert_eq!(ApiAudience::Public.to_string(), "public");
        assert_eq!(ApiAudience::Internal.to_string(), "internal");
    }
}
