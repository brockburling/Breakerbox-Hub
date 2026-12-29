//! The list of what an install made, kept in the install folder.

use crate::places::{OLD_UNINSTALL_KEY, RUN_KEY, Scope, UNINSTALL_KEY};
use crate::setup::{OLD_SHORTCUT, SHORTCUT};
use crate::registry::{Hive, Key};
use crate::{SetupError, while_doing};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MANIFEST_FILE: &str = "install.json";

/// Registry keys under here belong to tests.
const TEST_KEYS: &str = r"Software\Breakerbox\Test\";

/// What an install made. Uninstalling removes exactly this.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Manifest {
    pub version: String,
    pub scope: Scope,
    /// The files put in the install folder, by name.
    pub files: Vec<String>,
    pub shortcuts: Vec<PathBuf>,
    pub uninstall_key: Key,
    pub run: Key,
    pub settings_dir: PathBuf,
    pub instance: String,
}

impl Manifest {
    /// The list in an install folder. An error when Setup didn't install
    /// into this folder.
    pub fn load(dir: &Path) -> Result<Manifest, SetupError> {
        let text = std::fs::read_to_string(dir.join(MANIFEST_FILE))
            .map_err(|_| SetupError(format!("Breakerbox Hub wasn't installed in {} by its Setup, so nothing there is touched.", dir.display())))?;
        serde_json::from_str(&text).map_err(|err| SetupError(format!("The list of what was installed doesn't look right ({err}), so nothing is removed.")))
    }

    pub fn save(&self, dir: &Path) -> Result<(), SetupError> {
        let text = serde_json::to_string_pretty(self).map_err(|err| SetupError(format!("Couldn't write the list of what was installed: {err}")))?;
        std::fs::write(dir.join(MANIFEST_FILE), text).map_err(while_doing("write the list of what was installed"))
    }

    /// Refuses a list that names anything an install wouldn't have made.
    /// The list sits in a folder other programs may be able to write to,
    /// and the uninstaller may run with Windows' permission, so it is
    /// never taken on trust.
    pub fn check(&self) -> Result<(), SetupError> {
        let plain_name = |name: &String| !name.is_empty() && name != "." && name != ".." && !name.contains(['\\', '/', ':']);
        // An install made under the old name is known by the old names.
        let ours = |key: &Key, real: &[&str], real_hives: &[Hive]| {
            (real.contains(&key.path.as_str()) && real_hives.contains(&key.hive)) || (key.hive == Hive::CurrentUser && key.path.starts_with(TEST_KEYS))
        };
        let right = self.files.iter().all(plain_name)
            && self.shortcuts.iter().all(|link| link.file_name().is_some_and(|name| name == SHORTCUT || name == OLD_SHORTCUT))
            && ours(&self.uninstall_key, &[UNINSTALL_KEY, OLD_UNINSTALL_KEY], &[Hive::CurrentUser, Hive::LocalMachine])
            && ours(&self.run, &[RUN_KEY], &[Hive::CurrentUser])
            && self.settings_dir.file_name().is_some_and(|name| name == breakerbox_core::NAME || name == breakerbox_core::OLD_NAME);
        if right { Ok(()) } else { Err(SetupError("The list of what was installed doesn't look right, so nothing is removed.".to_string())) }
    }
}
