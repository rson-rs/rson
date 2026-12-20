//! Sources of modules: [`RsonLoader`], [`FsLoader`] and [`MemoryLoader`].

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;

/// The file extension of modules loaded by [`FsLoader`].
pub const MODULE_EXTENSION: &str = "rson";

/// Loads the text of modules named in `use` statements.
pub trait RsonLoader {
    /// Returns the text of the module at `path` (`["user", "address"]` for `user::address`), or `None` if
    /// there is no such module. The empty path is the root of the package.
    fn load(&self, path: &[String]) -> io::Result<Option<String>>;
}

/// Loads modules from files: `user::address` is `<root>/user/address.rson`.
#[derive(Debug, Clone)]
pub struct FsLoader {
    root: PathBuf,
}

impl FsLoader {
    /// Creates a loader for the package in the directory `root`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
}

impl RsonLoader for FsLoader {
    fn load(&self, path: &[String]) -> io::Result<Option<String>> {
        if path.is_empty() {
            return Ok(None);
        }

        let mut file = self.root.clone();
        file.extend(path);
        file.set_extension(MODULE_EXTENSION);

        match std::fs::read_to_string(file) {
            Ok(text) => Ok(Some(text)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(err),
        }
    }
}

/// Loads modules from strings kept in memory.
///
/// ```
/// use rson_rs::de::{self, loader::MemoryLoader};
///
/// let loader = MemoryLoader::new()
///     .with_module("limits", "struct Limits { min: u8 = 1, max: u8 = 9 }")
///     .with_module("main", "use package::limits::Limits; Limits { max: 5, .. }");
///
/// let limits: (u8, u8) = de::builder()
///     .with_loader(loader)
///     .from_module("main")?
///     .deserialize()
///     .map(|limits: std::collections::BTreeMap<String, u8>| (limits["min"], limits["max"]))?;
/// assert_eq!(limits, (1, 5));
/// # Ok::<(), rson_rs::RsonDeError>(())
/// ```
#[derive(Debug, Default, Clone)]
pub struct MemoryLoader {
    modules: HashMap<Vec<String>, String>,
}

impl MemoryLoader {
    /// Creates a loader without modules.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a module. `path` is its path from the root of the package, for example `user::address`; the
    /// empty string is the root itself.
    pub fn with_module(mut self, path: impl AsRef<str>, text: impl Into<String>) -> Self {
        self.modules.insert(split_module_path(path.as_ref()), text.into());
        self
    }
}

impl RsonLoader for MemoryLoader {
    fn load(&self, path: &[String]) -> io::Result<Option<String>> {
        Ok(self.modules.get(path).cloned())
    }
}

/// Splits `user::address` into its segments.
pub fn split_module_path(path: &str) -> Vec<String> {
    path.split("::")
        .filter(|segment| !segment.is_empty())
        .map(str::to_string)
        .collect()
}
