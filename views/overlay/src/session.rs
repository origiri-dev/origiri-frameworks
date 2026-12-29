//! How a menu around the pointer is used, whatever it looks like: hold what
//! opened it, move, and let go; or let go at once, and click.

/// What a menu waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuMode {
    /// What opened it is held, and the pointer has not left the middle yet.
    Pending,
    /// The pointer left the middle: letting go chooses.
    Hold,
    /// It stays open until a click.
    Toggle,
}

/// What comes of an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    StayOpen,
    /// The item at this index was chosen.
    Confirm(usize),
    Cancel,
}

/// An open menu. Which item is where is up to the caller, who tells the one the
/// pointer is at, or `None` in the middle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuSession {
    mode: MenuMode,
    selected: Option<usize>,
}

impl MenuSession {
    /// Opened by something that is held now, and will be let go of.
    pub fn held() -> Self {
        Self {
            mode: MenuMode::Pending,
            selected: None,
        }
    }

    /// Opened by something that is not held.
    pub fn opened() -> Self {
        Self {
            mode: MenuMode::Toggle,
            selected: None,
        }
    }

    pub fn mode(&self) -> MenuMode {
        self.mode
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// The pointer is at an item. Returns whether that is another one.
    pub fn point(&mut self, item: Option<usize>) -> bool {
        if self.mode == MenuMode::Pending && item.is_some() {
            self.mode = MenuMode::Hold;
        }
        std::mem::replace(&mut self.selected, item) != item
    }

    /// What opened it was let go of.
    pub fn release(&mut self) -> Outcome {
        match self.mode {
            MenuMode::Pending => {
                self.mode = MenuMode::Toggle;
                Outcome::StayOpen
            }
            MenuMode::Hold => self.selected.map_or(Outcome::Cancel, Outcome::Confirm),
            MenuMode::Toggle => Outcome::StayOpen,
        }
    }

    /// The pointer clicked at an item.
    pub fn click(&mut self, item: Option<usize>) -> Outcome {
        self.selected = item;
        item.map_or(Outcome::Cancel, Outcome::Confirm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holding_moving_and_letting_go_chooses() {
        let mut menu = MenuSession::held();
        assert!(menu.point(Some(1)));
        assert!(!menu.point(Some(1)));
        assert_eq!(menu.mode(), MenuMode::Hold);
        assert_eq!(menu.release(), Outcome::Confirm(1));

        // Back in the middle, nothing is chosen.
        let mut menu = MenuSession::held();
        menu.point(Some(1));
        assert!(menu.point(None));
        assert_eq!(menu.release(), Outcome::Cancel);
    }

    #[test]
    fn letting_go_at_once_leaves_it_open_for_a_click() {
        let mut menu = MenuSession::held();
        assert_eq!(menu.release(), Outcome::StayOpen);
        menu.point(Some(2));
        assert_eq!(menu.mode(), MenuMode::Toggle);
        assert_eq!(menu.release(), Outcome::StayOpen);
        assert_eq!(menu.click(Some(2)), Outcome::Confirm(2));
        assert_eq!(MenuSession::opened().click(None), Outcome::Cancel);
    }
}
