//! Extension filters ("Images: png, jpg").

/// A named set of file extensions. An empty set matches every file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Filter {
    pub label: String,
    extensions: Vec<String>,
}

impl Filter {
    /// `extensions` are given without the dot, any case (`["PNG", "jpg"]`).
    pub fn new(
        label: impl Into<String>,
        extensions: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Self {
        Self {
            label: label.into(),
            extensions: extensions
                .into_iter()
                .map(|e| e.as_ref().trim_start_matches(['*', '.']).to_lowercase())
                .filter(|e| !e.is_empty())
                .collect(),
        }
    }

    /// Matches every file.
    pub fn all() -> Self {
        Self::new("All files", std::iter::empty::<&str>())
    }

    pub fn extensions(&self) -> &[String] {
        &self.extensions
    }

    pub fn matches(&self, file_name: &str) -> bool {
        if self.extensions.is_empty() {
            return true;
        }
        let Some((stem, ext)) = file_name.rsplit_once('.') else {
            return false;
        };
        !stem.is_empty() && self.extensions.iter().any(|e| e.eq_ignore_ascii_case(ext))
    }

    /// The extension a saved file gets when its name has none.
    pub fn default_extension(&self) -> Option<&str> {
        self.extensions.first().map(String::as_str)
    }

    /// The label with its extensions, e.g. `Images (*.png, *.jpg)`.
    pub fn display_label(&self) -> String {
        if self.extensions.is_empty() {
            self.label.clone()
        } else {
            let list: Vec<String> = self.extensions.iter().map(|e| format!("*.{e}")).collect();
            format!("{} ({})", self.label, list.join(", "))
        }
    }
}
