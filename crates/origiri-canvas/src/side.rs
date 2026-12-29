//! Edge anchor side enum shared across canvas views (board, node-graph, etc.).

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Side {
    Top = 0,
    Right = 1,
    Bottom = 2,
    Left = 3,
}

impl Side {
    pub const ALL: [Side; 4] = [Side::Top, Side::Right, Side::Bottom, Side::Left];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn is_horizontal(self) -> bool {
        matches!(self, Side::Left | Side::Right)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_lists_the_four_sides_in_index_order() {
        assert_eq!(Side::ALL.map(Side::index), [0, 1, 2, 3]);
    }

    #[test]
    fn only_left_and_right_are_horizontal() {
        assert!(Side::Left.is_horizontal() && Side::Right.is_horizontal());
        assert!(!Side::Top.is_horizontal() && !Side::Bottom.is_horizontal());
    }
}
