//! Why a file of Tiles' own could not be used, told two ways. Everything in a
//! tool result reaches the model provider, and a path under the home folder
//! names the user's account (ADR-013). So [`Failure`] prints without the path,
//! and only [`Failure::to_person`], for a line the user's own command prints,
//! names it.

use std::fmt;
use std::path::Path;

/// A failure about a file or folder of Tiles' own.
#[derive(Clone, PartialEq, Eq)]
pub struct Failure {
    model: String,
    person: String,
}

impl Failure {
    /// The failure `say` puts in words around the place it is given: `noun`
    /// alone, or for the person `noun` and `path`.
    pub(crate) fn at(noun: &str, path: &Path, say: impl Fn(&str) -> String) -> Self {
        Self {
            model: say(noun),
            person: say(&format!("{noun} {}", shown(path))),
        }
    }

    /// [`Failure::at`] where the person reads `path` with no noun before it.
    pub(crate) fn at_path(noun: &str, path: &Path, say: impl Fn(&str) -> String) -> Self {
        Self {
            model: say(noun),
            person: say(&shown(path)),
        }
    }

    /// The failure with its path, for a line the user's own command prints;
    /// never for a tool result.
    #[must_use]
    pub fn to_person(&self) -> String {
        self.person.clone()
    }
}

fn shown(path: &Path) -> String {
    tiles_term::sanitize::line(&path.display().to_string(), 200)
}

/// A failure that names no file, the same to both.
impl From<&str> for Failure {
    fn from(text: &str) -> Self {
        Self {
            model: text.to_string(),
            person: text.to_string(),
        }
    }
}

// Written by hand so a debug print names no path either.
impl fmt::Debug for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Failure").field(&self.model).finish()
    }
}

/// The failure without its path.
impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.model)
    }
}

#[cfg(test)]
mod tests {
    use super::Failure;

    #[test]
    fn only_the_persons_telling_names_the_file() {
        let path = std::path::Path::new("/home/planted/cache");
        let f = Failure::at("the cache", path, |p| format!("cannot read {p}: why"));
        assert_eq!(f.to_string(), "cannot read the cache: why");
        assert_eq!(
            f.to_person(),
            "cannot read the cache /home/planted/cache: why"
        );
        let nested = crate::card::Refusal::Cache(f.clone());
        for said in [
            f.to_string(),
            format!("{f:?}"),
            format!("{f:#?}"),
            nested.to_string(),
            format!("{nested:?}"),
        ] {
            assert!(!said.contains('/') && !said.contains("planted"), "{said}");
        }
    }
}
