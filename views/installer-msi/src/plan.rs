//! Pure translation from an `origiri_installer::Plan` to Windows Installer operations
//! and public properties (`ADDLOCAL`, `REMOVE`, `INSTALLFOLDER`, ...).

use origiri_installer::{Plan, ProductState, Selection};

use crate::config::MsiConfig;

/// Concrete MSI operation executed by the elevated worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MsiOperation {
    Install {
        addlocal: String,
    },
    Modify {
        addlocal: String,
        remove: Option<String>,
    },
    Repair,
    Uninstall {
        product_code: Option<String>,
    },
}

/// Translates a package-independent [`Plan`] into an [`MsiOperation`] plus extra
/// `PROPERTY=VALUE` pairs.
pub fn translate_plan(
    config: &MsiConfig,
    plan: &Plan,
    installed: Option<&ProductState>,
) -> (MsiOperation, Vec<(String, String)>) {
    let mut properties = Vec::new();
    match plan {
        Plan::Install {
            components,
            destination,
        } => {
            if let Some(dir_prop) = &config.install_dir_property {
                properties.push((dir_prop.clone(), destination.to_string_lossy().into_owned()));
            }
            (
                MsiOperation::Install {
                    addlocal: selected_features(config, components),
                },
                properties,
            )
        }
        Plan::Change { components } => {
            let addlocal = selected_features(config, components);
            let remove = unselected_features(config, components, installed);
            (MsiOperation::Modify { addlocal, remove }, properties)
        }
        Plan::Repair => (MsiOperation::Repair, properties),
        Plan::Uninstall { .. } => {
            let product_code = installed
                .and_then(|st| st.product_code.clone())
                .or_else(|| config.bundled_product_code.clone());
            (MsiOperation::Uninstall { product_code }, properties)
        }
    }
}

fn selected_features(config: &MsiConfig, selection: &Selection) -> String {
    config
        .features
        .iter()
        .filter(|(id, _)| selection.contains(id.as_str()))
        .map(|(_, feat)| feat.as_str())
        .collect::<Vec<_>>()
        .join(",")
}

fn unselected_features(
    config: &MsiConfig,
    desired: &Selection,
    installed: Option<&ProductState>,
) -> Option<String> {
    let removed: Vec<&str> = config
        .features
        .iter()
        .filter(|(id, _)| {
            !desired.contains(id.as_str())
                && installed.is_none_or(|st| st.selection.contains(id.as_str()))
        })
        .map(|(_, feat)| feat.as_str())
        .collect();
    (!removed.is_empty()).then(|| removed.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;
    use origiri_installer::{Component, ComponentSet, DataPolicy, Text};
    use std::path::PathBuf;

    fn setup() -> (ComponentSet, MsiConfig) {
        let set = ComponentSet {
            components: vec![
                Component::required("core", Text::en("Core")),
                Component::optional("browser", Text::en("Browser"), true),
                Component::optional("desktop", Text::en("Desktop"), false),
                Component::optional("path", Text::en("PATH"), false),
            ],
            groups: Vec::new(),
        };
        let cfg = MsiConfig::new("nitium.msi", r"SOFTWARE\Nitium")
            .embedded(&[], Some("{BUNDLED}"))
            .feature("core", "Core")
            .feature("browser", "BrowserIntegration")
            .feature("desktop", "DesktopShortcut")
            .feature("path", "CliPath")
            .install_dir_property("INSTALLFOLDER");
        (set, cfg)
    }

    #[test]
    fn install_plan_populates_addlocal_and_destination_property() {
        let (set, cfg) = setup();
        let sel = Selection::of(&set, ["browser", "path"]);
        let plan = Plan::Install {
            components: sel,
            destination: PathBuf::from(r"D:\Apps\Nitium"),
        };
        let (op, props) = translate_plan(&cfg, &plan, None);
        assert_eq!(
            op,
            MsiOperation::Install {
                addlocal: "Core,BrowserIntegration,CliPath".into()
            }
        );
        assert_eq!(
            props,
            vec![("INSTALLFOLDER".into(), r"D:\Apps\Nitium".into())]
        );
    }

    #[test]
    fn change_plan_derives_addlocal_and_remove_from_installed_state() {
        let (set, cfg) = setup();
        let prev = ProductState {
            version: Some("1.0.0".into()),
            product_code: Some("{INSTALLED}".into()),
            install_dir: PathBuf::from(r"C:\Program Files\Nitium"),
            selection: Selection::of(&set, ["browser", "desktop"]),
        };
        let desired = Selection::of(&set, ["path"]);
        let (op, props) = translate_plan(
            &cfg,
            &Plan::Change {
                components: desired,
            },
            Some(&prev),
        );
        assert!(props.is_empty());
        assert_eq!(
            op,
            MsiOperation::Modify {
                addlocal: "Core,CliPath".into(),
                remove: Some("BrowserIntegration,DesktopShortcut".into()),
            }
        );
    }

    #[test]
    fn uninstall_prefers_installed_product_code_then_bundled() {
        let (set, cfg) = setup();
        let prev = ProductState {
            version: Some("1.0.0".into()),
            product_code: Some("{INSTALLED}".into()),
            install_dir: PathBuf::from(r"C:\Program Files\Nitium"),
            selection: Selection::defaults(&set),
        };
        let plan = Plan::Uninstall {
            data: DataPolicy::Keep,
        };
        let (op, _) = translate_plan(&cfg, &plan, Some(&prev));
        assert_eq!(
            op,
            MsiOperation::Uninstall {
                product_code: Some("{INSTALLED}".into())
            }
        );

        let (op_fallback, _) = translate_plan(&cfg, &plan, None);
        assert_eq!(
            op_fallback,
            MsiOperation::Uninstall {
                product_code: Some("{BUNDLED}".into())
            }
        );
    }
}
