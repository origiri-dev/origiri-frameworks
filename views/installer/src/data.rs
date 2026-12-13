//! User data an application leaves behind, and how it is removed on uninstall.
//!
//! An application can keep data in several places (on Windows the roaming and the
//! local app-data folders), so the data is a list of [`DataLocation`]s. Removal is
//! plain `std::fs`, reports one [`RemoveOutcome`] per location, and never swallows
//! an error.

use std::fs;
use std::io;
use std::path::{Component as PathComponent, Path, PathBuf};

use crate::lang::Text;
use crate::plan::DataPolicy;
use crate::spec::SpecError;

/// A well-known per-user base folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnownFolder {
    /// `%APPDATA%` on Windows.
    Roaming,
    /// `%LOCALAPPDATA%` on Windows.
    Local,
    Documents,
}

/// What a location holds. Cache is regenerable, so it never needs the user's consent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataRole {
    Settings,
    Cache,
    Logs,
    Other,
}

impl DataRole {
    /// Removed on every uninstall, whatever the user chose about their data.
    pub fn is_disposable(self) -> bool {
        matches!(self, Self::Cache)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataLocation {
    pub root: KnownFolder,
    /// Relative to `root`, e.g. `origiri/nitium`. Must not escape `root`.
    pub path: PathBuf,
    pub role: DataRole,
    /// What the user loses, shown on the confirm page ("settings and bookmarks").
    pub summary: Text,
}

impl DataLocation {
    pub fn new(root: KnownFolder, path: impl Into<PathBuf>, role: DataRole, summary: Text) -> Self {
        Self {
            root,
            path: path.into(),
            role,
            summary,
        }
    }

    pub(crate) fn validate(&self) -> Result<(), SpecError> {
        let unsafe_path = || SpecError::UnsafeDataPath(self.path.display().to_string());
        let mut any = false;
        for part in self.path.components() {
            match part {
                PathComponent::Normal(_) => any = true,
                PathComponent::CurDir => {}
                _ => return Err(unsafe_path()),
            }
        }
        if any { Ok(()) } else { Err(unsafe_path()) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UserData {
    pub locations: Vec<DataLocation>,
}

impl UserData {
    pub fn new(locations: Vec<DataLocation>) -> Self {
        Self { locations }
    }

    /// The locations `policy` removes: everything for `Purge`, only disposable data for `Keep`.
    pub fn removed_by(&self, policy: DataPolicy) -> Vec<&DataLocation> {
        self.locations
            .iter()
            .filter(|l| policy == DataPolicy::Purge || l.role.is_disposable())
            .collect()
    }

    /// The locations that survive `Keep`, i.e. what a "delete my data" choice adds.
    pub fn user_owned(&self) -> Vec<&DataLocation> {
        self.locations
            .iter()
            .filter(|l| !l.role.is_disposable())
            .collect()
    }
}

/// Maps a [`KnownFolder`] to a directory on this machine.
pub trait FolderResolver {
    fn resolve(&self, folder: KnownFolder) -> Option<PathBuf>;
}

/// Resolves from environment variables (`APPDATA`, `LOCALAPPDATA`, `USERPROFILE`).
/// Platform backends may provide a stricter resolver.
#[derive(Debug, Clone, Copy, Default)]
pub struct EnvFolders;

impl FolderResolver for EnvFolders {
    fn resolve(&self, folder: KnownFolder) -> Option<PathBuf> {
        let var = |name: &str| {
            std::env::var_os(name)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        match folder {
            KnownFolder::Roaming => var("APPDATA"),
            KnownFolder::Local => var("LOCALAPPDATA"),
            KnownFolder::Documents => var("USERPROFILE").map(|p| p.join("Documents")),
        }
    }
}

/// A resolver with fixed folders, for previews and tests.
#[derive(Debug, Clone, Default)]
pub struct FixedFolders {
    pub roaming: Option<PathBuf>,
    pub local: Option<PathBuf>,
    pub documents: Option<PathBuf>,
}

impl FolderResolver for FixedFolders {
    fn resolve(&self, folder: KnownFolder) -> Option<PathBuf> {
        match folder {
            KnownFolder::Roaming => self.roaming.clone(),
            KnownFolder::Local => self.local.clone(),
            KnownFolder::Documents => self.documents.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoveStatus {
    Removed,
    /// Nothing was there.
    Absent,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoveOutcome {
    /// The resolved folder, or the relative path when the root could not be resolved.
    pub path: PathBuf,
    pub status: RemoveStatus,
}

impl RemoveOutcome {
    pub fn is_failure(&self) -> bool {
        matches!(self.status, RemoveStatus::Failed(_))
    }
}

/// Removes the locations `policy` selects. After a folder is removed, its now-empty
/// parents below the root are removed too (never the root, never a non-empty folder).
pub fn remove_user_data(
    data: &UserData,
    policy: DataPolicy,
    folders: &dyn FolderResolver,
) -> Vec<RemoveOutcome> {
    data.removed_by(policy)
        .into_iter()
        .map(|location| {
            let Some(root) = folders.resolve(location.root) else {
                return RemoveOutcome {
                    path: location.path.clone(),
                    status: RemoveStatus::Failed("the base folder is unknown".into()),
                };
            };
            let target = root.join(&location.path);
            let status = remove_dir(&target, &root);
            RemoveOutcome {
                path: target,
                status,
            }
        })
        .collect()
}

fn remove_dir(target: &Path, root: &Path) -> RemoveStatus {
    match fs::symlink_metadata(target) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return RemoveStatus::Absent,
        Err(e) => return RemoveStatus::Failed(e.to_string()),
        Ok(_) => {}
    }
    if let Err(e) = fs::remove_dir_all(target) {
        return RemoveStatus::Failed(e.to_string());
    }
    let mut parent = target.parent();
    while let Some(dir) = parent {
        if dir == root || !dir.starts_with(root) || fs::remove_dir(dir).is_err() {
            break;
        }
        parent = dir.parent();
    }
    RemoveStatus::Removed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "origiri-installer-{name}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn data() -> UserData {
        UserData::new(vec![
            DataLocation::new(
                KnownFolder::Roaming,
                "origiri/app",
                DataRole::Settings,
                Text::en("settings"),
            ),
            DataLocation::new(
                KnownFolder::Local,
                "origiri/app",
                DataRole::Cache,
                Text::en("cache"),
            ),
        ])
    }

    fn folders(base: &Path) -> FixedFolders {
        FixedFolders {
            roaming: Some(base.join("roaming")),
            local: Some(base.join("local")),
            documents: None,
        }
    }

    #[test]
    fn purge_removes_both_and_empty_parents_only() {
        let base = scratch("purge");
        let f = folders(&base);
        for root in ["roaming", "local"] {
            fs::create_dir_all(base.join(root).join("origiri/app/sub")).unwrap();
            fs::write(base.join(root).join("origiri/app/sub/f"), "x").unwrap();
        }
        // Another application's data in the shared parent must survive.
        fs::create_dir_all(base.join("local/origiri/other")).unwrap();

        let out = remove_user_data(&data(), DataPolicy::Purge, &f);
        assert!(
            out.iter().all(|o| o.status == RemoveStatus::Removed),
            "{out:?}"
        );
        assert!(
            !base.join("roaming/origiri").exists(),
            "empty parent is pruned"
        );
        assert!(base.join("roaming").exists(), "the root is never removed");
        assert!(base.join("local/origiri/other").exists());
        assert!(!base.join("local/origiri/app").exists());
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn keep_removes_only_disposable_data() {
        let base = scratch("keep");
        let f = folders(&base);
        fs::create_dir_all(base.join("roaming/origiri/app")).unwrap();
        fs::create_dir_all(base.join("local/origiri/app")).unwrap();

        let out = remove_user_data(&data(), DataPolicy::Keep, &f);
        assert_eq!(out.len(), 1);
        assert!(base.join("roaming/origiri/app").exists());
        assert!(!base.join("local/origiri/app").exists());
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn missing_and_unresolvable_locations_are_reported() {
        let base = scratch("missing");
        let out = remove_user_data(&data(), DataPolicy::Purge, &folders(&base));
        assert!(out.iter().all(|o| o.status == RemoveStatus::Absent));

        let none = FixedFolders::default();
        let out = remove_user_data(&data(), DataPolicy::Purge, &none);
        assert!(out.iter().all(RemoveOutcome::is_failure));
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn locations_must_stay_inside_their_root() {
        let ok = |p: &str| {
            DataLocation::new(KnownFolder::Local, p, DataRole::Cache, Text::en("x")).validate()
        };
        assert!(ok("origiri/app").is_ok());
        assert!(ok("./app").is_ok());
        assert!(ok("").is_err());
        assert!(ok("..").is_err());
        assert!(ok("a/../../b").is_err());
        assert!(ok("/etc").is_err());
    }
}
