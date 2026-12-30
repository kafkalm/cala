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

fn unmerged(card: Card, board: &Board) -> bool {
    matches!(card, Card::Topic(i) if pending_git(&board.data["topics"][i]))
}

fn filtered(cards: &[Card], board: &Board) -> Vec<Card> {
    cards
        .iter()
        .copied()
        .filter(|r| matches!(r, Card::Undo(_)) || unmerged(*r, board))
        .collect()
}

struct DoneFilter {
    project: String,
    top: ListOffset,
    visible: Option<String>,
    all: Vec<Card>,
    total: usize,
}

#[derive(Default)]
pub(crate) struct Layout {
    filter: Option<DoneFilter>,
    pub(super) unmerged: usize,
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
        self.unmerged = rows[2].iter().filter(|row| unmerged(**row, board)).count();
        if self.filter.as_ref().is_some_and(|f| f.project != project) {
            self.filter = None;
        }
        if let Some(filter) = &mut self.filter {
            filter.all = std::mem::take(&mut rows[2]);
            filter.total = filter
                .all
                .iter()
                .filter(|r| matches!(r, Card::Topic(_)))
                .count();
            rows[2] = filtered(&filter.all, board);
        }
        for (lane, cards) in self.lanes.iter_mut().zip(rows) {
            lane.replace(cards, board, previous);
        }
        if self.unmerged == 0 {
            self.show_all(board);
        }
    }

    pub(super) fn filtered(&self) -> bool {
        self.filter.is_some()
    }

    pub(super) fn toggle_done(&mut self, board: &Board, project: &str) {
        if self.filtered() {
            self.show_all(board);
            return;
        }
        let lane = &mut self.lanes[2];
        let top = lane.list.logical_scroll_top();
        let visible = lane
            .cards
            .get(top.item_ix)
            .and_then(|row| row.topic(board))
            .map(str::to_owned);
        let total = lane.topics;
        let all = std::mem::take(&mut lane.cards);
        lane.replace(filtered(&all, board), board, None);
        lane.list.scroll_to(ListOffset {
            item_ix: 0,
            offset_in_item: px(0.),
        });
        self.filter = Some(DoneFilter {
            project: project.into(),
            top,
            visible,
            all,
            total,
        });
    }

    fn show_all(&mut self, board: &Board) {
        if let Some(f) = self.filter.take() {
            let top = anchor(f.top, f.visible.as_deref(), &f.all, board);
            self.lanes[2].replace(f.all, board, None);
            self.lanes[2].list.scroll_to(top);
        }
    }

    pub(super) fn card(&self, lane: usize, row: usize) -> Option<Card> {
        self.lanes[lane].cards.get(row).copied()
    }

    pub(crate) fn position(&self, board: &Board, id: &str) -> Option<(usize, usize)> {
        let column = lane(board.topic(id));
        position(&self.lanes[column].cards, board, id).map(|index| (column, index))
    }

    pub(crate) fn reveal(&mut self, board: &Board, id: &str) {
        self.show_all(board);
        if let Some((column, row)) = self.position(board, id) {
            self.lanes[column].list.scroll_to_reveal_item(row);
        }
    }

    pub(crate) fn topic_count(&self, lane: usize) -> usize {
        if lane == 2
            && let Some(f) = &self.filter
        {
            return f.total;
        }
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
    // A project filter changes lane membership, but not the session stacks.
    pub(crate) fn filter_project(&mut self) {
        self.board_layout
            .update(&self.board, None, &self.prefs.project, &self.receipts);
    }

    pub(crate) fn reindex(&mut self) {
        self.reindex_from(None);
    }

    pub(crate) fn reindex_from(&mut self, previous: Option<&Board>) {
        self.board_layout
            .update(&self.board, previous, &self.prefs.project, &self.receipts);
        self.refresh_stacks();
        self.refresh_forward_targets();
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

    #[test]
    fn done_filter_restores_anchor_and_clears_on_navigation_or_last_merge() {
        let mut data = json!({"topics":[
            {"id":"one","project_id":"p","status":"done","git":{"state":"pending"}},
            {"id":"two","project_id":"p","status":"done","git":{"state":"unknown"}},
            {"id":"three","project_id":"q","status":"done","git":{"state":"merged"}}
        ]});
        let board = Board::index(data.clone());
        let mut layout = Layout::default();
        layout.update(&board, None, "", &[]);
        layout.lanes[2].list.scroll_to(offset(1, 8.));
        layout.toggle_done(&board, "");
        assert_eq!(layout.topic_count(2), 3);
        assert_eq!(layout.row_count(2), 1);
        assert_eq!(layout.card(2, 0), Some(Card::Topic(0)));
        assert_eq!(layout.lanes[2].list.logical_scroll_top(), offset(0, 0.));
        data["topics"][2]["timing"] = json!({"finished_at":999});
        let next = Board::index(data.clone());
        layout.update(&next, Some(&board), "", &[]);
        layout.toggle_done(&next, "");
        assert_eq!(layout.lanes[2].list.logical_scroll_top(), offset(2, 8.));
        layout.toggle_done(&next, "");
        layout.reveal(&next, "two");
        assert!(!layout.filtered());
        layout.toggle_done(&next, "");
        layout.update(&next, None, "p", &[]);
        assert!(!layout.filtered());
        layout.toggle_done(&next, "p");
        data["topics"][0]["git"]["state"] = json!("merged");
        let merged = Board::index(data);
        layout.update(&merged, Some(&next), "p", &[]);
        assert!(!layout.filtered());
        assert_eq!(layout.row_count(2), 2);
    }
}
