//! The folder being looked at, with back / forward history.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Navigator {
    current: PathBuf,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
}

/// One breadcrumb segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub label: String,
    pub path: PathBuf,
}

impl Navigator {
    pub fn new(start: impl Into<PathBuf>) -> Self {
        Self {
            current: start.into(),
            back: Vec::new(),
            forward: Vec::new(),
        }
    }

    pub fn current(&self) -> &Path {
        &self.current
    }

    /// Goes to `path`, recording history. A move to where it already is changes nothing.
    pub fn go(&mut self, path: impl Into<PathBuf>) {
        let path = path.into();
        if path == self.current {
            return;
        }
        self.back.push(std::mem::replace(&mut self.current, path));
        self.forward.clear();
    }

    pub fn can_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    pub fn can_up(&self) -> bool {
        self.current.parent().is_some()
    }

    pub fn back(&mut self) -> bool {
        let Some(prev) = self.back.pop() else {
            return false;
        };
        self.forward
            .push(std::mem::replace(&mut self.current, prev));
        true
    }

    pub fn forward(&mut self) -> bool {
        let Some(next) = self.forward.pop() else {
            return false;
        };
        self.back.push(std::mem::replace(&mut self.current, next));
        true
    }

    pub fn up(&mut self) -> bool {
        match self.current.parent().map(Path::to_path_buf) {
            Some(parent) => {
                self.go(parent);
                true
            }
            None => false,
        }
    }

    /// Root-first segments of the current path, for a breadcrumb.
    pub fn segments(&self) -> Vec<Segment> {
        let mut out: Vec<Segment> = self
            .current
            .ancestors()
            .map(|p| Segment {
                label: p.file_name().map_or_else(
                    || p.to_string_lossy().into_owned(),
                    |n| n.to_string_lossy().into_owned(),
                ),
                path: p.to_path_buf(),
            })
            .collect();
        out.reverse();
        out
    }
}
