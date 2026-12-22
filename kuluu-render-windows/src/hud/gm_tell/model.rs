use std::collections::VecDeque;

use bevy::prelude::{Message, Resource};
use kuluu_snapshot::{GmTellOutcome, GmTellPrompt};

/// Prompts the client holds, the open one included.
pub const GM_TELL_SLOTS: usize = 4;

/// One answer to a prompt, for the reply tell.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct GmTellReply {
    pub sender: String,
    pub title: String,
    pub outcome: GmTellOutcome,
}

/// Unanswered prompts in arrival order. The front one is open.
#[derive(Resource, Debug, Default)]
pub struct GmTellQueue {
    prompts: VecDeque<GmTellPrompt>,
}

impl GmTellQueue {
    /// Takes `prompt`, or returns the slots-full reply when no slot is free.
    pub fn offer(&mut self, prompt: GmTellPrompt) -> Option<GmTellReply> {
        if self.prompts.len() >= GM_TELL_SLOTS {
            return Some(GmTellReply {
                sender: prompt.sender,
                title: prompt.title,
                outcome: GmTellOutcome::SlotsFull,
            });
        }
        self.prompts.push_back(prompt);
        None
    }

    pub fn front(&self) -> Option<&GmTellPrompt> {
        self.prompts.front()
    }

    pub fn len(&self) -> usize {
        self.prompts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.prompts.is_empty()
    }

    /// Closes the open prompt with the choice at `choice`, or cancels it for
    /// `None`. A row outside the choices answers nothing.
    pub fn resolve(&mut self, choice: Option<usize>) -> Option<GmTellReply> {
        let outcome = match choice {
            Some(row) => GmTellOutcome::Picked(self.front()?.choices.get(row)?.clone()),
            None => GmTellOutcome::Canceled,
        };
        let prompt = self.prompts.pop_front()?;
        Some(GmTellReply {
            sender: prompt.sender,
            title: prompt.title,
            outcome,
        })
    }

    pub fn clear(&mut self) {
        self.prompts.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prompt(title: &str) -> GmTellPrompt {
        GmTellPrompt {
            sender: "Gm".into(),
            title: title.into(),
            choices: vec!["A".into(), "B".into()],
        }
    }

    #[test]
    fn four_prompts_open_in_order_and_later_ones_are_invalidated() {
        let mut queue = GmTellQueue::default();
        for title in ["Q1", "Q2", "Q3", "Q4"] {
            assert_eq!(queue.offer(prompt(title)), None);
        }
        for title in ["Q5", "Q6"] {
            let reply = queue.offer(prompt(title)).expect("no slot");
            assert_eq!(reply.title, title);
            assert_eq!(reply.outcome, GmTellOutcome::SlotsFull);
        }
        for title in ["Q1", "Q2", "Q3", "Q4"] {
            assert_eq!(queue.front().map(|p| p.title.as_str()), Some(title));
            let reply = queue.resolve(Some(1)).expect("open prompt");
            assert_eq!(reply.title, title);
            assert_eq!(reply.outcome, GmTellOutcome::Picked("B".into()));
        }
        assert!(queue.is_empty());
    }

    #[test]
    fn cancel_closes_and_an_outside_row_keeps_the_prompt() {
        let mut queue = GmTellQueue::default();
        queue.offer(prompt("Q"));
        assert_eq!(queue.resolve(Some(2)), None);
        assert_eq!(queue.len(), 1);
        let reply = queue.resolve(None).expect("open prompt");
        assert_eq!(reply.outcome, GmTellOutcome::Canceled);
        assert_eq!(queue.resolve(None), None);
    }
}
