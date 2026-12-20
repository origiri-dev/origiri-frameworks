//! Declarative application specification driving `origiri-installer`.
//!
//! Consuming applications describe their metadata, components, destination
//! policy, optional user-data directory, optional post-install launch target,
//! and MSI metadata through [`InstallerSpec`].

use std::path::PathBuf;

use crate::i18n::Language;

/// Bilingual (English / Japanese) string pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalizedText {
    pub en: String,
    pub ja: String,
}

impl LocalizedText {
    pub fn new(en: impl Into<String>, ja: impl Into<String>) -> Self {
        Self {
            en: en.into(),
            ja: ja.into(),
        }
    }

    /// Returns the localized string for `lang`.
    pub fn get(&self, lang: Language) -> &str {
        match lang {
            Language::En => &self.en,
            Language::Ja => &self.ja,
        }
    }
}

/// An installable component displayed on the Components wizard step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentSpec {
    /// Stable component identifier (e.g. `"core"`, `"gui"`).
    pub id: String,
    /// Feature identifier passed to MSI `ADDLOCAL` / `REMOVE` (e.g. `"Core"`, `"Gui"`).
    pub msi_feature: String,
    /// Required components are always installed and cannot be unchecked.
    pub required: bool,
    /// Initial selection state on a fresh install.
    pub default_enabled: bool,
    /// Visual group index; when consecutive components have different groups,
    /// the UI inserts a subtle horizontal separator between them.
    pub group: u8,
    /// Optional binary filename inside the install folder used to detect
    /// whether this component is already installed.
    pub probe_binary: Option<String>,
    pub label: LocalizedText,
    pub description: LocalizedText,
}

impl ComponentSpec {
    pub fn required(
        id: impl Into<String>,
        msi_feature: impl Into<String>,
        label: LocalizedText,
        description: LocalizedText,
    ) -> Self {
        Self {
            id: id.into(),
            msi_feature: msi_feature.into(),
            required: true,
            default_enabled: true,
            group: 0,
            probe_binary: None,
            label,
            description,
        }
    }

    pub fn optional(
        id: impl Into<String>,
        msi_feature: impl Into<String>,
        default_enabled: bool,
        label: LocalizedText,
        description: LocalizedText,
    ) -> Self {
        Self {
            id: id.into(),
            msi_feature: msi_feature.into(),
            required: false,
            default_enabled,
            group: 1,
            probe_binary: None,
            label,
            description,
        }
    }

    pub fn with_group(mut self, group: u8) -> Self {
        self.group = group;
        self
    }

    pub fn with_probe_binary(mut self, binary: impl Into<String>) -> Self {
        self.probe_binary = Some(binary.into());
        self
    }
}

/// Whether the installation folder is fixed by the package or user-editable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DestinationPolicy {
    /// Read-only install path (e.g. fixed per-machine `Program Files\<app>`).
    Fixed(PathBuf),
    /// User-editable install path with a default suggestion.
    Editable {
        default: PathBuf,
        /// Optional MSI property name set to the chosen path (e.g. `"INSTALLFOLDER"`).
        msi_property: Option<String>,
    },
}

impl DestinationPolicy {
    pub fn default_path(&self) -> &PathBuf {
        match self {
            Self::Fixed(p) => p,
            Self::Editable { default, .. } => default,
        }
    }

    pub fn is_editable(&self) -> bool {
        matches!(self, Self::Editable { .. })
    }

    pub fn msi_property(&self) -> Option<&str> {
        match self {
            Self::Fixed(_) => None,
            Self::Editable { msi_property, .. } => msi_property.as_deref(),
        }
    }
}

/// Optional per-user data directory that the user can opt to delete on uninstall.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserDataSpec {
    /// Human-readable path shown in the UI (e.g. `"%LOCALAPPDATA%\\omniput"`).
    pub display_path: String,
    /// Environment variable pointing to the base directory (e.g. `"LOCALAPPDATA"`).
    pub env_var: String,
    /// Subdirectory beneath `env_var` (e.g. `"omniput"`).
    pub subdir: String,
    /// Localized description of what lives inside this directory
    /// (e.g. `"settings, paired devices, and logs"`).
    pub contents_summary: LocalizedText,
}

impl UserDataSpec {
    /// Resolves the concrete path on the current host, or `None` if `env_var` is unset.
    pub fn resolve_path(&self) -> Option<PathBuf> {
        let base = std::env::var_os(&self.env_var).filter(|v| !v.is_empty())?;
        Some(PathBuf::from(base).join(&self.subdir))
    }
}

/// Optional application binary offered on the Finish screen ("Open app when finished").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchSpec {
    /// Executable filename inside the install directory (e.g. `"omniput-gui.exe"`).
    pub exe_name: String,
    /// If `Some(id)`, the launch option is only shown when component `id` is installed.
    pub required_component_id: Option<String>,
    pub label: LocalizedText,
    pub description: LocalizedText,
}

/// Windows Installer (MSI) metadata for [`crate::backend::windows_msi::MsiBackend`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MsiSpec {
    /// Registry key under `HKLM` storing `Version`, `ProductCode`, and `InstallDir`
    /// (e.g. `"SOFTWARE\\omniput"`).
    pub registry_subkey: String,
    /// Core binary checked in the default install folder when no registry key exists yet.
    pub probe_core_binary: String,
    /// Optional MSI property populated with the interactive user's `DOMAIN\User` SAM name
    /// (e.g. `"OMNIPUT_INSTALL_USER"`).
    pub install_user_property: Option<String>,
    /// Named Pipe prefix used between the UI process and elevated `--msi-worker`
    /// (e.g. `"omniput-installer"`).
    pub pipe_prefix: String,
}

/// Complete declarative description of an installer built on `origiri-installer`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallerSpec {
    pub app_name: String,
    pub version: String,
    pub license_short: String,
    pub license_detail: LocalizedText,
    pub tagline: LocalizedText,
    /// Optional custom Welcome body for a fresh installation.
    pub welcome_fresh_body: Option<LocalizedText>,
    /// Optional custom Maintenance choice descriptions.
    pub maintenance_change_desc: Option<LocalizedText>,
    pub maintenance_repair_desc: Option<LocalizedText>,
    pub maintenance_uninstall_desc: Option<LocalizedText>,
    /// Optional primary note shown on the Confirm page for install/update/modify/repair.
    pub confirm_install_note: Option<LocalizedText>,
    /// Optional primary note shown on the Confirm page for uninstall.
    pub confirm_uninstall_note: Option<LocalizedText>,
    pub destination: DestinationPolicy,
    pub components: Vec<ComponentSpec>,
    pub user_data: Option<UserDataSpec>,
    pub launch: Option<LaunchSpec>,
    pub msi: Option<MsiSpec>,
}

impl InstallerSpec {
    /// Returns `true` when at least one optional (non-required) component is defined.
    pub fn has_optional_components(&self) -> bool {
        self.components.iter().any(|c| !c.required)
    }

    /// Returns the component with `id`, if present.
    pub fn component(&self, id: &str) -> Option<&ComponentSpec> {
        self.components.iter().find(|c| c.id == id)
    }
}
