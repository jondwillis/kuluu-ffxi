//! The Help Desk's support request tree, read from the install.
//!
//! Provenance (kuluu-next-p67v): FTABLE file id 5813 is `ROM/19/62.DAT` on
//! game 30261102_0, a text file that opens `DEF DATASET`. It holds nodes and
//! links. A node is `DEF SELECTNODE n` or `DEF QUESTIONNODE n` with a
//! `HEADER`, a `HELP` and numbered `SLOT` rows. A question node also has
//! `EVAL` keys and one text `SLOT`. `HEADER` and each `SLOT`
//! carry the text in four languages: Japanese, English, German and French.
//! A link is `DEF LINK n` with one `UP slot node target` line: choosing
//! `slot` of `node` leads to `target`. The reference lists the four root
//! slots and the first question with these English texts.

use std::collections::BTreeMap;

use crate::archive::DatRoot;

/// File id of the support request tree (`ROM/19/62.DAT` on game 30261102_0).
pub const SUPPORT_TREE_FILE_ID: u32 = 5813;

/// Builds whose tree was read. Others retain safe rejection.
pub const SUPPORT_TREE_CLIENTS: &[&str] = &["retail-2026-11"];

/// The root node of the tree.
pub const ROOT_NODE: u32 = 0;

/// The values the `DISP` conditions test, as this client is: the Windows build,
/// in the field. A slot whose condition fails is not listed.
const DISPLAY_FACTS: [(&str, &str); 2] = [("GENERIC.PLATFORM", "win"), ("GAME.INFIELD", "on")];

/// Whether a `DISP slot "name" "S:eq|S:ne" "value"` line lists its slot. A
/// name outside [`DISPLAY_FACTS`] lists it.
fn displayed(line: &str) -> bool {
    let fields = quoted(line);
    let [name, op, value] = &fields[..] else {
        return true;
    };
    DISPLAY_FACTS
        .iter()
        .find(|(fact, _)| *fact == name.as_str())
        .is_none_or(|(_, held)| (*held == value.as_str()) == (op == "S:eq"))
}

/// Position of the English text among the four languages.
const ENGLISH: usize = 1;

/// The `SLOT` key of a question node's text row, and the position of its
/// English prompt among the quoted fields.
const INPUT_KEY: &str = "GMCALL.INPUT";
const ENGLISH_PROMPT: usize = 3;

/// One row of a node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupportSlot {
    pub slot: u32,
    pub text: String,
    /// The node this slot leads to. [`SupportTree::parse`] lists no row without one.
    pub target: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupportNode {
    pub id: u32,
    /// The question or notice above the rows; empty for the root.
    pub header: String,
    pub slots: Vec<SupportSlot>,
}

/// A `QUESTIONNODE`: the page that takes the typed text of a support request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupportQuestion {
    pub id: u32,
    /// The notice above the rows.
    pub header: String,
    /// The prompt of the text row; empty when the node takes no text.
    pub prompt: String,
    /// The `EVAL` keys, as `GROUP.KEY`.
    pub evals: Vec<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SupportTree {
    data_set: u32,
    nodes: BTreeMap<u32, SupportNode>,
    questions: BTreeMap<u32, SupportQuestion>,
}

/// The quoted fields of one line. A quote inside a field is written `\"`.
fn quoted(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = None::<String>;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (&mut field, c) {
            (None, '"') => field = Some(String::new()),
            (None, _) => {}
            (Some(text), '\\') if chars.peek() == Some(&'"') => {
                text.push('"');
                chars.next();
            }
            (Some(_), '"') => fields.extend(field.take()),
            (Some(text), c) => text.push(c),
        }
    }
    fields
}

fn english(line: &str) -> Option<String> {
    quoted(line)
        .get(ENGLISH)
        .map(|text| text.replace("\\n", "\n").trim_end().to_string())
}

fn numbers(line: &str) -> Vec<u32> {
    line.split_whitespace()
        .filter_map(|word| word.parse().ok())
        .collect()
}

impl SupportTree {
    /// `None` when the bytes are not a dataset or hold no root node.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        // The text is Shift-JIS and Latin; only the English field is read.
        let text: String = bytes.iter().map(|&b| char::from(b)).collect();
        let data_set = text
            .strip_prefix("DEF DATASET")?
            .split_whitespace()
            .next()?
            .parse()
            .ok()?;
        let mut questions = BTreeMap::new();
        let mut question: Option<SupportQuestion> = None;
        let mut nodes = BTreeMap::new();
        let mut links = Vec::new();
        let mut current: Option<SupportNode> = None;
        for line in text.lines().map(str::trim) {
            if let Some(rest) = line.strip_prefix("DEF SELECTNODE ") {
                current = rest.trim().parse().ok().map(|id| SupportNode {
                    id,
                    header: String::new(),
                    slots: Vec::new(),
                });
            } else if let Some(rest) = line.strip_prefix("DEF QUESTIONNODE ") {
                question = rest.trim().parse().ok().map(|id| SupportQuestion {
                    id,
                    header: String::new(),
                    prompt: String::new(),
                    evals: Vec::new(),
                });
            } else if line == "END NODE" {
                if let Some(node) = current.take() {
                    nodes.insert(node.id, node);
                }
                if let Some(question) = question.take() {
                    questions.insert(question.id, question);
                }
            } else if let Some(rest) = line.strip_prefix("HEADER ") {
                let header = english(rest).unwrap_or_default();
                if let Some(node) = current.as_mut() {
                    node.header = header;
                } else if let Some(question) = question.as_mut() {
                    question.header = header;
                }
            } else if let Some(rest) = line.strip_prefix("EVAL ") {
                if let Some(question) = question.as_mut() {
                    question.evals.extend(quoted(rest).into_iter().next());
                }
            } else if let Some(rest) = line.strip_prefix("SLOT ") {
                if let Some(question) = question.as_mut() {
                    let fields = quoted(rest);
                    if fields.get(1).is_some_and(|key| key == INPUT_KEY) {
                        question.prompt = fields.get(ENGLISH_PROMPT).cloned().unwrap_or_default();
                    }
                } else if let (Some(node), Some(&slot)) = (current.as_mut(), numbers(rest).first())
                {
                    if let Some(text) = english(rest) {
                        node.slots.push(SupportSlot {
                            slot,
                            text,
                            target: None,
                        });
                    }
                }
            } else if let Some(rest) = line.strip_prefix("DISP ") {
                if let (Some(node), Some(&slot)) = (current.as_mut(), numbers(rest).first()) {
                    if !displayed(rest) {
                        node.slots.retain(|row| row.slot != slot);
                    }
                }
            } else if let Some(rest) = line.strip_prefix("UP ") {
                if let [slot, node, target] = numbers(rest)[..] {
                    links.push((node, slot, target));
                }
            }
        }
        for (node, slot, target) in links {
            if let Some(row) = nodes
                .get_mut(&node)
                .and_then(|node| node.slots.iter_mut().find(|row| row.slot == slot))
            {
                row.target = Some(target);
            }
        }
        for node in nodes.values_mut() {
            node.slots.retain(|row| row.target.is_some());
        }
        nodes.contains_key(&ROOT_NODE).then_some(Self {
            data_set,
            nodes,
            questions,
        })
    }

    /// `None` for an unsupported build or a file that does not parse.
    pub fn open(root: &DatRoot) -> Option<Self> {
        if !SUPPORT_TREE_CLIENTS.contains(&root.profile().name()) {
            return None;
        }
        let location = root.resolve(SUPPORT_TREE_FILE_ID).ok()?;
        Self::parse(&std::fs::read(location.path_under(root)).ok()?)
    }

    pub fn node(&self, id: u32) -> Option<&SupportNode> {
        self.nodes.get(&id)
    }

    pub fn question(&self, id: u32) -> Option<&SupportQuestion> {
        self.questions.get(&id)
    }

    /// Every question node, in id order.
    pub fn questions(&self) -> impl Iterator<Item = &SupportQuestion> {
        self.questions.values()
    }

    /// The number after `DEF DATASET`.
    pub fn data_set(&self) -> u32 {
        self.data_set
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "DEF DATASET 1\n  DEF SELECTNODE 0\n    LABEL \"ROOT NODE\"\n    HEADER \"\" \"\" \"\" \"\"\n    SLOT 1 \"j1\" \"Report it.\" \"d\" \"f\"\n    SLOT 2 \"j2\" \"Stuck.\" \"d\" \"f\"\n  END NODE\n  DEF SELECTNODE 1\n    HEADER \"jh\" \"Have you read it?\\n\" \"dh\" \"fh\"\n    SLOT 1 \"j\" \"Yes.\" \"d\" \"f\"\n  END NODE\n  DEF LINK 1\n    UP 1 0 1\n  END LINK\nEND DATASET\n";

    #[test]
    fn root_slots_lead_to_linked_nodes_with_english_text() {
        let tree = SupportTree::parse(SAMPLE.as_bytes()).unwrap();
        let root = tree.node(ROOT_NODE).unwrap();
        assert_eq!(root.slots.len(), 1, "slot 2 has no link");
        assert_eq!(root.slots[0].text, "Report it.");
        assert_eq!(root.slots[0].target, Some(1));
        assert_eq!(tree.node(1).unwrap().header, "Have you read it?");
    }

    #[test]
    fn a_slot_is_listed_only_when_its_display_condition_holds() {
        let text = "DEF DATASET 1\n  DEF SELECTNODE 0\n    SLOT 1 \"j\" \"Console.\"\n    DISP 1 \"GENERIC.PLATFORM\" \"S:eq\" \"ps2\"\n    SLOT 2 \"j\" \"Windows.\"\n    DISP 2 \"GENERIC.PLATFORM\" \"S:eq\" \"win\"\n    SLOT 3 \"j\" \"Lobby.\"\n    DISP 3 \"GAME.INFIELD\" \"S:ne\" \"on\"\n  END NODE\n  DEF LINK 1\n    UP 1 0 1\n    UP 2 0 1\n    UP 3 0 1\n  END LINK\nEND DATASET\n";
        let tree = SupportTree::parse(text.as_bytes()).unwrap();
        let rows: Vec<_> = tree
            .node(ROOT_NODE)
            .unwrap()
            .slots
            .iter()
            .map(|slot| slot.text.as_str())
            .collect();
        assert_eq!(rows, ["Windows."]);
    }

    #[test]
    fn a_question_node_keeps_its_keys_prompt_and_the_data_set() {
        let text = "DEF DATASET 2003022101\n  DEF SELECTNODE 0\n    SLOT 1 \"j\" \"Stuck.\"\n  END NODE\n  DEF QUESTIONNODE 4\n    HEADER \"j\" \"A GM will be called.\\n\"\n    EVAL \"GMREPORT.GMCALL\"\n    EVAL \"EXEC.RESCUE\"\n    SLOT 1 \"Input:REQUIRE\" \"GMCALL.INPUT\" \"j\" \"Please describe your problem.\"\n  END NODE\n  DEF LINK 1\n    UP 1 0 4\n  END LINK\nEND DATASET\n";
        let tree = SupportTree::parse(text.as_bytes()).unwrap();
        assert_eq!(tree.data_set(), 2003022101);
        assert_eq!(tree.node(ROOT_NODE).unwrap().slots[0].target, Some(4));
        let question = tree.question(4).unwrap();
        assert_eq!(question.header, "A GM will be called.");
        assert_eq!(question.prompt, "Please describe your problem.");
        assert_eq!(question.evals, ["GMREPORT.GMCALL", "EXEC.RESCUE"]);
        assert!(tree.node(4).is_none());
    }

    #[test]
    fn installed_rescue_question_is_node_four() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let Some(tree) = SupportTree::open(&root) else {
            return;
        };
        assert_eq!(tree.data_set(), 2003022101);
        let rescue: Vec<u32> = (0..64)
            .filter(|id| {
                tree.question(*id)
                    .is_some_and(|q| q.evals.iter().any(|key| key == "EXEC.RESCUE"))
            })
            .collect();
        assert_eq!(rescue, [4]);
        assert_eq!(
            tree.question(4).unwrap().prompt,
            "Please describe your problem."
        );
    }

    #[test]
    fn escaped_quotes_stay_inside_their_field() {
        assert_eq!(
            quoted(r#"SLOT 1 "a" "Why \"????\"?" "c""#),
            ["a", "Why \"????\"?", "c"]
        );
    }

    #[test]
    fn other_files_are_rejected() {
        assert!(SupportTree::parse(b"XISTRING").is_none());
        assert!(SupportTree::parse(b"DEF DATASET 1\n").is_none());
    }

    #[test]
    fn installed_tree_lists_the_four_requests_and_the_first_question() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let Some(tree) = SupportTree::open(&root) else {
            return;
        };
        let requests: Vec<_> = tree
            .node(ROOT_NODE)
            .unwrap()
            .slots
            .iter()
            .map(|slot| slot.text.as_str())
            .collect();
        assert_eq!(
            requests,
            [
                "I want to report a violation of the PlayOnline user agreement.",
                "I can't move my character or log out of the game.",
                "I need help with the game controls.",
                "I need technical support."
            ]
        );
        let first = tree.node(tree.node(ROOT_NODE).unwrap().slots[0].target.unwrap());
        let first = first.unwrap();
        assert_eq!(
            first.header,
            "Have you read the list of prohibited behavior in the PlayOnline user agreement?"
        );
        let rows: Vec<_> = first.slots.iter().map(|slot| slot.text.as_str()).collect();
        assert_eq!(rows, ["Yes, I have.", "No. Please elaborate."]);
    }

    #[test]
    fn installed_technical_support_answers_are_the_linked_rows() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let Some(tree) = SupportTree::open(&root) else {
            return;
        };
        let node = |id: u32| tree.node(id).unwrap();
        let answers: Vec<_> = node(38).slots.iter().map(|slot| slot.slot).collect();
        assert_eq!(answers, [7, 3, 4]);
        for id in [23, 44] {
            let rows: Vec<_> = node(id)
                .slots
                .iter()
                .map(|slot| (slot.slot, slot.target))
                .collect();
            assert_eq!(rows, [(1, Some(4))], "node {id}");
        }
    }
}
