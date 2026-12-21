use ffxi_dat::scheduler::{
    is_control_flow_opcode, TimedStage, CF_COMPARE_VALUE_OP, CF_FIELD_SELECTOR_OP, CF_MASK_TEST_OP,
    CONTROL_FLOW_BLOCK_CLOSE, CONTROL_FLOW_BLOCK_OPEN, CONTROL_FLOW_BRANCH_FALSE,
    CONTROL_FLOW_BRANCH_TRUE, CONTROL_FLOW_CONDITION,
};

#[derive(Clone, Copy, Debug)]
pub struct Guard {
    condition: usize,
    expected: bool,
}

// FFXiMain.dll 30261102_0 condition handler VA 0x1005D200 compares the two popped words:
// ops 0x0B..0x10 are !=, ==, >=, <=, > and <, and 0x11 tests the right word's bits against the left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Compare {
    Eq,
    Ne,
    Ge,
    Le,
    Gt,
    Lt,
    Mask,
}

#[derive(Clone, Copy, Debug)]
pub struct Test {
    pub field: u32,
    pub value: Option<u32>,
    compare: Compare,
    supported: bool,
}

impl Test {
    pub fn matches(self, value: u32) -> bool {
        match (self.compare, self.value) {
            (Compare::Mask, Some(want)) => value & want != 0,
            (Compare::Eq, Some(want)) => value == want,
            (Compare::Ne, Some(want)) => value != want,
            (Compare::Ge, Some(want)) => value >= want,
            (Compare::Le, Some(want)) => value <= want,
            (Compare::Gt, Some(want)) => value > want,
            (Compare::Lt, Some(want)) => value < want,
            (_, None) => value != 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Decision {
    Pending,
    Known(bool),
    Unavailable,
}

#[derive(Clone, Debug)]
struct Condition {
    frame: u32,
    parents: Vec<Guard>,
    test: Test,
    decision: Decision,
}

#[derive(Default)]
struct Frame {
    guard: Option<Guard>,
    opened: bool,
    inner_closed: bool,
    last_inner: Option<Guard>,
    is_test: bool,
}

/// Branch decisions belong to one running routine, including its delayed child stages.
#[derive(Clone, Debug, Default)]
pub struct Branches {
    conditions: Vec<Condition>,
    pub stage_guards: Vec<Vec<Guard>>,
}

impl Branches {
    pub fn parse(
        &mut self,
        stages: impl IntoIterator<Item = TimedStage>,
    ) -> Vec<(TimedStage, Vec<Guard>)> {
        self.parse_within(stages, &[])
    }

    /// Parses a routine that runs only where `outer` admits it, such as a sub-routine started
    /// inside another routine's branch. Its conditions wait for those guards, and its stages carry
    /// them ahead of its own.
    pub fn parse_within(
        &mut self,
        stages: impl IntoIterator<Item = TimedStage>,
        outer: &[Guard],
    ) -> Vec<(TimedStage, Vec<Guard>)> {
        let guards_in = |frames: &[Frame]| -> Vec<Guard> {
            outer
                .iter()
                .copied()
                .chain(frames.iter().filter_map(|frame| frame.guard))
                .collect()
        };
        let mut frames: Vec<Frame> = Vec::new();
        let mut field = None;
        let mut value = None;
        let mut compare = Compare::Eq;
        let mut supported = true;
        let mut content = Vec::new();
        for timed in stages {
            let stage = timed.stage;
            match stage.raw_type {
                CONTROL_FLOW_CONDITION => {
                    if let Some(arg) = stage.control_flow {
                        match arg.op {
                            CF_FIELD_SELECTOR_OP => field = arg.operand,
                            CF_COMPARE_VALUE_OP => value = Some(arg.operand),
                            CF_MASK_TEST_OP => compare = Compare::Mask,
                            0x0b => compare = Compare::Ne,
                            0x0c => compare = Compare::Eq,
                            0x0d => compare = Compare::Ge,
                            0x0e => compare = Compare::Le,
                            0x0f => compare = Compare::Gt,
                            0x10 => compare = Compare::Lt,
                            _ => supported = false,
                        }
                    }
                }
                CONTROL_FLOW_BRANCH_TRUE => {
                    let selector = field.take();
                    let condition = self.conditions.len();
                    self.conditions.push(Condition {
                        frame: timed.frame,
                        parents: guards_in(&frames),
                        test: Test {
                            field: selector.unwrap_or(u32::MAX),
                            value: value.take().flatten(),
                            compare: std::mem::replace(&mut compare, Compare::Eq),
                            supported: std::mem::replace(&mut supported, true)
                                && selector.is_some(),
                        },
                        decision: Decision::Pending,
                    });
                    frames.push(Frame {
                        guard: Some(Guard {
                            condition,
                            expected: true,
                        }),
                        is_test: true,
                        ..Default::default()
                    });
                }
                CONTROL_FLOW_BLOCK_OPEN => {
                    let guard = match frames.last_mut() {
                        Some(frame) if !frame.opened => {
                            frame.opened = true;
                            continue;
                        }
                        Some(frame) if frame.inner_closed => frame.last_inner.map(|guard| Guard {
                            condition: guard.condition,
                            expected: !guard.expected,
                        }),
                        _ => None,
                    };
                    frames.push(Frame {
                        guard,
                        opened: true,
                        ..Default::default()
                    });
                }
                CONTROL_FLOW_BLOCK_CLOSE => {
                    if let Some(frame) = frames.pop() {
                        if frame.is_test {
                            if let Some(parent) = frames.last_mut() {
                                parent.inner_closed = true;
                                parent.last_inner = frame.guard;
                            }
                        }
                    }
                }
                CONTROL_FLOW_BRANCH_FALSE => {}
                _ => {}
            }
            if !is_control_flow_opcode(stage.raw_type) {
                content.push((timed, guards_in(&frames)));
            }
        }
        content
    }

    pub fn decide_with(&mut self, frame: u32, mut evaluate: impl FnMut(Test) -> Option<bool>) {
        for index in 0..self.conditions.len() {
            if !matches!(self.conditions[index].decision, Decision::Pending) {
                continue;
            }
            let parents = self.admitted(&self.conditions[index].parents);
            if parents == Some(false) {
                self.conditions[index].decision = Decision::Unavailable;
            } else if parents == Some(true) && self.conditions[index].frame <= frame {
                self.conditions[index].decision = if self.conditions[index].test.supported {
                    evaluate(self.conditions[index].test)
                        .map_or(Decision::Unavailable, Decision::Known)
                } else {
                    Decision::Unavailable
                };
            }
        }
    }

    // The legacy damage selector consumes random choices for every test in source order.
    pub fn decide_all_with(&mut self, mut evaluate: impl FnMut(Test) -> Option<bool>) {
        for condition in &mut self.conditions {
            condition.decision =
                evaluate(condition.test).map_or(Decision::Unavailable, Decision::Known);
        }
    }

    pub fn admitted(&self, guards: &[Guard]) -> Option<bool> {
        let mut pending = false;
        for guard in guards {
            match self.conditions[guard.condition].decision {
                Decision::Known(value) if value != guard.expected => return Some(false),
                Decision::Unavailable => return Some(false),
                Decision::Pending => pending = true,
                Decision::Known(_) => {}
            }
        }
        if pending {
            None
        } else {
            Some(true)
        }
    }

    pub fn stage_admitted(&self, index: usize) -> Option<bool> {
        self.stage_guards
            .get(index)
            .map_or(Some(true), |guards| self.admitted(guards))
    }

    pub fn pending(&self) -> bool {
        self.conditions
            .iter()
            .any(|condition| matches!(condition.decision, Decision::Pending))
    }

    pub fn last_decision_frame(&self) -> u32 {
        self.conditions
            .iter()
            .filter(|condition| matches!(condition.decision, Decision::Known(_)))
            .map(|condition| condition.frame)
            .max()
            .unwrap_or(0)
    }
}
