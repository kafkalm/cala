//! A lane's card order and GPUI scroll position always describe the same snapshot.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Card {
    Topic(usize),
    Undo(usize),
}

impl Card {
    fn topic(self, board: &Board) -> Option<&str> {
        match self {
            Self::Topic(index) => Some(board.data["topics"][index].s("id")),
            Self::Undo(_) => None,
        }
    }
}

fn position(cards: &[Card], board: &Board, id: &str) -> Option<usize> {
    cards.iter().position(|card| card.topic(board) == Some(id))
}

// Follow the visible Topic by identity, including a partially scrolled first
// card. At the very top, new arrivals should instead become visible.
fn anchor(mut top: ListOffset, visible: Option<&str>, next: &[Card], board: &Board) -> ListOffset {
    if (top.item_ix > 0 || top.offset_in_item > px(0.))
        && let Some(id) = visible
    {
        if let Some(index) = position(next, board, id) {
            top.item_ix = index;
        } else {
            // The Topic left this lane. Keep its slot, not its pixel offset
            // inside a different card. ListState clamps a shortened list.
            top.offset_in_item = px(0.);
        }
    }
    top
}

pub(super) struct Lane {
    cards: Vec<Card>,
    pub(super) list: ListState,
    topics: usize,
}

impl Default for Lane {
    fn default() -> Self {
        Self {
            cards: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(200.)),
            topics: 0,
        }
    }
}

impl Lane {
    fn replace(&mut self, cards: Vec<Card>, board: &Board, previous: Option<&Board>) {
        let count = cards.len();
        self.topics = cards
            .iter()
            .filter(|row| matches!(row, Card::Topic(_)))
            .count();
        if let Some(previous) = previous {
            let top = self.list.logical_scroll_top();
            let visible = self
                .cards
                .get(top.item_ix)
                .and_then(|row| row.topic(previous));
            let top = anchor(top, visible, &cards, board);
            if self.list.item_count() == count {
                self.list.remeasure_items(0..count);
            } else {
                self.list.reset(count);
            }
            self.list.scroll_to(top);
        } else {
            self.list.reset(count);
        }
        self.cards = cards;
    }
}

#[derive(Default)]
pub(crate) struct Layout {
    pub(super) lanes: [Lane; 3],
    pub(super) horizontal: ScrollHandle,
}

impl Layout {
    fn update(
        &mut self,
        board: &Board,
        previous: Option<&Board>,
        project: &str,
        receipts: &[topic::Receipt],
    ) {
        let mut rows = board
            .lanes(project)
            .map(|lane| lane.into_iter().map(Card::Topic).collect::<Vec<_>>());
        for (index, receipt) in receipts.iter().enumerate() {
            let cards = &mut rows[receipt.lane];
            if let Some(at) = position(cards, board, &receipt.id) {
                cards.remove(at);
            }
            cards.insert(receipt.position.min(cards.len()), Card::Undo(index));
        }
        for (lane, cards) in self.lanes.iter_mut().zip(rows) {
            lane.replace(cards, board, previous);
        }
    }

    pub(super) fn card(&self, lane: usize, row: usize) -> Option<Card> {
        self.lanes[lane].cards.get(row).copied()
    }

    pub(crate) fn position(&self, board: &Board, id: &str) -> Option<(usize, usize)> {
        let column = lane(board.topic(id));
        position(&self.lanes[column].cards, board, id).map(|index| (column, index))
    }

    pub(crate) fn reveal(&self, board: &Board, id: &str) {
        if let Some((column, row)) = self.position(board, id) {
            self.lanes[column].list.scroll_to_reveal_item(row);
        }
    }

    pub(crate) fn topic_count(&self, lane: usize) -> usize {
        self.lanes[lane].topics
    }

    pub(crate) fn row_count(&self, lane: usize) -> usize {
        self.lanes[lane].cards.len()
    }

    pub(crate) fn scrolled(&self, lane: usize) -> bool {
        let offset = self.lanes[lane].list.scroll_px_offset_for_scrollbar();
        offset.y.abs() > px(1.)
    }

    pub(crate) fn first_height(&self, lane: usize) -> Option<f32> {
        self.lanes[lane]
            .list
            .bounds_for_item(0)
            .map(|b| f32::from(b.size.height))
    }
}

impl Cala {
    pub(crate) fn reindex(&mut self) {
        self.reindex_from(None);
    }

    pub(crate) fn reindex_from(&mut self, previous: Option<&Board>) {
        self.board_layout
            .update(&self.board, previous, &self.prefs.project, &self.receipts);
        self.refresh_stacks();
    }

    pub(crate) fn remeasure(&self, topic: &str) {
        if let Some((column, row)) = self.board_layout.position(&self.board, topic) {
            self.board_layout.lanes[column]
                .list
                .remeasure_items(row..row + 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Board, Card, Layout, ListOffset, anchor, json, px};

    fn offset(row: usize, inset: f32) -> ListOffset {
        ListOffset {
            item_ix: row,
            offset_in_item: px(inset),
        }
    }

    #[test]
    fn new_arrivals_appear_at_the_top_without_moving_a_partially_read_topic() {
        let old = Board::index(json!({"topics":[{"id":"a"},{"id":"b"}]}));
        let next = Board::index(json!({"topics":[{"id":"new"},{"id":"a"},{"id":"b"}]}));
        let mut layout = Layout::default();
        for (before, after) in [
            (offset(0, 0.), offset(0, 0.)),
            (offset(0, 12.5), offset(1, 12.5)),
            (offset(1, 0.), offset(2, 0.)),
        ] {
            layout.update(&old, None, "", &[]);
            layout.lanes[1].list.scroll_to(before);
            layout.update(&next, Some(&old), "", &[]);
            assert_eq!(layout.lanes[1].list.logical_scroll_top(), after);
        }
    }

    #[test]
    fn a_topic_changing_lanes_does_not_transfer_its_inset_to_the_next_row() {
        let old = Board::index(json!({"topics":[{"id":"a"},{"id":"b"}]}));
        let next = Board::index(json!({"topics":[
            {"id":"a"},{"id":"b","status":"done"},{"id":"c"}
        ]}));
        let mut layout = Layout::default();
        layout.update(&old, None, "", &[]);
        layout.lanes[1].list.scroll_to(offset(1, 23.));
        layout.update(&next, Some(&old), "", &[]);
        assert_eq!(layout.lanes[1].list.logical_scroll_top(), offset(1, 0.));
        assert_eq!(layout.position(&next, "b"), Some((2, 0)));
        assert_eq!(layout.position(&next, "c"), Some((1, 1)));
    }

    #[test]
    fn undo_rows_take_space_without_counting_as_topics() {
        let board = Board::index(json!({"topics":[{"id":"archived"},{"id":"visible"}]}));
        let mut layout = Layout::default();
        let cards = vec![Card::Undo(0), Card::Topic(1)];
        assert_eq!(
            anchor(offset(0, 8.), Some("visible"), &cards, &board),
            offset(1, 8.)
        );
        layout.lanes[1].replace(cards, &board, None);
        assert_eq!(layout.row_count(1), 2);
        assert_eq!(layout.topic_count(1), 1);
        assert_eq!(layout.position(&board, "archived"), None);
        assert_eq!(layout.position(&board, "visible"), Some((1, 1)));
    }
}
