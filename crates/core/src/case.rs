//! The structured record of one problem, from first message to confirmed fix.

use crate::gate::Proposal;
use crate::pc::Check;
use crate::service::ServiceCard;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Understand,
    Investigate,
    Test,
    Explain,
    Approve,
    Verify,
    Finished,
}

/// What the case is waiting for. Only the matching button moves it on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Waiting {
    /// AutoMend is working.
    Nothing,
    Answer,
    SoundTest,
    Approval,
    /// A fix was applied or guided; only the user can say if it worked.
    Confirmation,
    Closed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Solved,
    NotSolved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TheoryState {
    Possible,
    Likely,
    /// The user confirmed that the fix for it worked.
    Confirmed,
    Wrong,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Theory {
    pub id: String,
    pub text: String,
    pub evidence_for: Vec<String>,
    pub evidence_against: Vec<String>,
    pub state: TheoryState,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub check: Check,
    pub time: u64,
    /// Goes up every time a fix fails, so old readings are not reused as new.
    pub round: u32,
    pub value: Option<Value>,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerdictKind {
    Software,
    SimpleHardware,
    Workshop,
    Danger,
    Unsure,
}

/// Settings pages the app may open for the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    Sound,
    Network,
    Storage,
    StartupApps,
    Updates,
    Bluetooth,
    Printers,
    Battery,
    Camera,
}

/// What the chat shows, in order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    User {
        text: String,
    },
    Say {
        text: String,
    },
    Checked {
        label: String,
        ok: bool,
    },
    Theory {
        theory: String,
    },
    Verdict {
        verdict: VerdictKind,
        text: String,
    },
    /// Where to take the PC and what it may cost.
    Service {
        card: Box<ServiceCard>,
    },
    SoundTest {
        text: String,
    },
    Proposal {
        proposal: Box<Proposal>,
        why: String,
        workaround: bool,
        answer: Option<bool>,
    },
    Applied {
        change_id: String,
        title: String,
        before: String,
        after: String,
        measured: Option<Measured>,
    },
    Problem {
        text: String,
    },
    Guide {
        text: String,
        steps: Vec<String>,
        open: Option<Place>,
    },
    Undone {
        title: String,
    },
    Finished {
        outcome: Outcome,
        summary: Vec<String>,
    },
}

/// The same measurement before and after a change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Measured {
    pub label: String,
    pub before: Vec<String>,
    pub after: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Case {
    pub id: String,
    pub created: u64,
    pub title: String,
    pub stage: Stage,
    pub waiting: Waiting,
    pub outcome: Option<Outcome>,
    /// What the user said. Reported, not confirmed.
    pub reported: Vec<String>,
    pub readings: Vec<Reading>,
    pub theories: Vec<Theory>,
    pub round: u32,
    pub changes: Vec<String>,
    pub events: Vec<Event>,
    /// Check that waits for the user's OK because it can be heard.
    pub pending_check: Option<Check>,
    /// Measurement to repeat after the pending proposal is applied.
    pub measure: Option<Check>,
    /// Exact text sent to the AI in this case.
    pub sent: Vec<String>,
}

impl Case {
    pub fn new(text: &str) -> Self {
        let mut title: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if title.chars().count() > 60 {
            title = title.chars().take(57).collect::<String>() + "...";
        }
        Self {
            id: crate::new_id(),
            created: crate::now_ms(),
            title,
            stage: Stage::Understand,
            waiting: Waiting::Nothing,
            outcome: None,
            reported: vec![text.into()],
            readings: vec![],
            theories: vec![],
            round: 0,
            changes: vec![],
            events: vec![Event::User { text: text.into() }],
            pending_check: None,
            measure: None,
            sent: vec![],
        }
    }

    /// Latest successful reading of a check in this round.
    pub fn reading(&self, check: &Check) -> Option<&Value> {
        self.readings
            .iter()
            .rev()
            .find(|r| r.check == *check && r.round == self.round)
            .and_then(|r| r.value.as_ref())
    }

    pub fn has_tried(&self, check: &Check) -> bool {
        self.readings
            .iter()
            .any(|r| r.check == *check && r.round == self.round)
    }

    pub fn theory(&self, id: &str) -> Option<&Theory> {
        self.theories.iter().find(|t| t.id == id)
    }

    /// Whether the latest fix visibly changed what was measured.
    pub fn last_fix_showed_in_checks(&self) -> bool {
        self.events
            .iter()
            .rev()
            .find_map(|e| match e {
                Event::Applied { measured, .. } => {
                    Some(measured.as_ref().is_some_and(|m| m.before != m.after))
                }
                Event::Guide { .. } => Some(false),
                _ => None,
            })
            .unwrap_or(false)
    }

    pub fn open_theory(&mut self) -> Option<&mut Theory> {
        self.theories
            .iter_mut()
            .rev()
            .find(|t| matches!(t.state, TheoryState::Likely | TheoryState::Possible))
    }
}
