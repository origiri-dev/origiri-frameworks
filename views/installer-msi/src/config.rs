//! Declarative mapping between an [`InstallerSpec`] and a Windows Installer `.msi` package.

use std::collections::BTreeSet;
use std::fmt;

use origiri_installer::{ComponentId, InstallerSpec};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MsiConfigError {
    EmptyFilename,
    EmptyRegistrySubkey,
    UnmappedComponent(String),
    UnknownComponent(String),
    EmptyFeatureName(String),
    DuplicateFeatureName(String),
}

impl fmt::Display for MsiConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyFilename => f.write_str("the MSI file name is empty"),
            Self::EmptyRegistrySubkey => f.write_str("the HKLM registry subkey is empty"),
            Self::UnmappedComponent(id) => {
                write!(f, "component `{id}` has no MSI feature mapping")
            }
            Self::UnknownComponent(id) => {
                write!(f, "MSI feature mapping references unknown component `{id}`")
            }
            Self::EmptyFeatureName(id) => {
                write!(f, "component `{id}` is mapped to an empty MSI feature name")
            }
            Self::DuplicateFeatureName(feat) => {
                write!(
                    f,
                    "MSI feature `{feat}` is mapped to more than one component"
                )
            }
        }
    }
}

impl std::error::Error for MsiConfigError {}

/// Package-specific wiring for [`crate::MsiBackend`].
#[derive(Debug, Clone)]
pub struct MsiConfig {
    pub msi_bytes: &'static [u8],
    pub msi_filename: String,
    pub bundled_product_code: Option<String>,
    /// Subkey under `HKLM` storing `Version`, `ProductCode`, and `InstallDir`
    /// (for example `r"SOFTWARE\Nitium"`).
    pub registry_subkey: String,
    /// Bijection between `origiri-installer` component ids and WiX `<Feature Id="...">` names.
    pub features: Vec<(ComponentId, String)>,
    /// Public MSI property receiving the destination folder on `Plan::Install`
    /// (for example `"INSTALLFOLDER"`).
    pub install_dir_property: Option<String>,
    /// Public MSI property receiving the interactive `DOMAIN\User` SAM name when set.
    pub install_user_property: Option<String>,
    /// Prefix for the temporary extraction folder and Named Pipe (`\\.\pipe\<prefix>-...`).
    pub pipe_prefix: String,
}

impl MsiConfig {
    pub fn new(msi_filename: impl Into<String>, registry_subkey: impl Into<String>) -> Self {
        Self {
            msi_bytes: &[],
            msi_filename: msi_filename.into(),
            bundled_product_code: None,
            registry_subkey: registry_subkey.into(),
            features: Vec::new(),
            install_dir_property: None,
            install_user_property: None,
            pipe_prefix: "origiri-installer".into(),
        }
    }

    pub fn embedded(
        mut self,
        msi_bytes: &'static [u8],
        bundled_product_code: Option<&str>,
    ) -> Self {
        self.msi_bytes = msi_bytes;
        self.bundled_product_code = bundled_product_code
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        self
    }

    pub fn feature(
        mut self,
        component_id: impl Into<String>,
        msi_feature: impl Into<String>,
    ) -> Self {
        self.features
            .push((ComponentId::new(component_id), msi_feature.into()));
        self
    }

    pub fn install_dir_property(mut self, property: impl Into<String>) -> Self {
        self.install_dir_property = Some(property.into());
        self
    }

    pub fn install_user_property(mut self, property: impl Into<String>) -> Self {
        self.install_user_property = Some(property.into());
        self
    }

    pub fn pipe_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.pipe_prefix = prefix.into();
        self
    }

    pub fn msi_feature_for(&self, component_id: &str) -> Option<&str> {
        self.features
            .iter()
            .find(|(id, _)| id.as_str() == component_id)
            .map(|(_, feat)| feat.as_str())
    }

    /// Verifies that this MSI configuration matches `spec`.
    pub fn validate(&self, spec: &InstallerSpec) -> Result<(), MsiConfigError> {
        if self.msi_filename.trim().is_empty() {
            return Err(MsiConfigError::EmptyFilename);
        }
        if self.registry_subkey.trim().is_empty() {
            return Err(MsiConfigError::EmptyRegistrySubkey);
        }

        let mut seen_features = BTreeSet::new();
        for (comp_id, feat) in &self.features {
            if spec.components.get(comp_id.as_str()).is_none() {
                return Err(MsiConfigError::UnknownComponent(comp_id.to_string()));
            }
            if feat.trim().is_empty() {
                return Err(MsiConfigError::EmptyFeatureName(comp_id.to_string()));
            }
            if !seen_features.insert(feat.as_str()) {
                return Err(MsiConfigError::DuplicateFeatureName(feat.clone()));
            }
        }

        for comp in &spec.components.components {
            if self.msi_feature_for(comp.id.as_str()).is_none() {
                return Err(MsiConfigError::UnmappedComponent(comp.id.to_string()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use origiri_installer::{Component, Destination, Text};
    use std::path::PathBuf;

    fn spec() -> InstallerSpec {
        let mut s = InstallerSpec::new("App", "1.0.0", Destination::Fixed(PathBuf::from("/app")));
        s.tagline = Text::en("tagline");
        s.components.components = vec![
            Component::required("core", Text::en("Core")),
            Component::optional("cli", Text::en("CLI"), false),
        ];
        s
    }

    #[test]
    fn config_validates_bijection_with_spec_components() {
        let s = spec();
        let valid = MsiConfig::new("app.msi", r"SOFTWARE\App")
            .feature("core", "Core")
            .feature("cli", "CliPath");
        assert_eq!(valid.validate(&s), Ok(()));

        let missing = MsiConfig::new("app.msi", r"SOFTWARE\App").feature("core", "Core");
        assert_eq!(
            missing.validate(&s),
            Err(MsiConfigError::UnmappedComponent("cli".into()))
        );

        let unknown = valid.clone().feature("extra", "Extra");
        assert_eq!(
            unknown.validate(&s),
            Err(MsiConfigError::UnknownComponent("extra".into()))
        );

        let dup_feat = MsiConfig::new("app.msi", r"SOFTWARE\App")
            .feature("core", "Core")
            .feature("cli", "Core");
        assert_eq!(
            dup_feat.validate(&s),
            Err(MsiConfigError::DuplicateFeatureName("Core".into()))
        );
    }
}
