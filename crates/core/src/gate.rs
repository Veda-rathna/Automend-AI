//! The safety gate. The only code in AutoMend that can change the PC.
//!
//! Order of a change, with no way to skip a step:
//! proposal (exact action + current state) -> user's yes to that proposal ->
//! state still as expected -> backup written and read back -> change ->
//! result read back.

use crate::action::{Action, Card};
use crate::pc::{Pc, PcError};
use crate::store::Store;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::Arc;

/// Proof that the gate allowed this write. The field is private, so no other
/// module can make one:
///
/// ```compile_fail
/// let p = automend_core::gate::Permit(());
/// ```
pub struct Permit(());

impl Permit {
    /// For the elevated helper process, which repeats the gate's state check
    /// itself. The user has approved in the app and in the system's own prompt.
    #[cfg(windows)]
    pub(crate) fn for_elevated_helper() -> Self {
        Permit(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    pub id: String,
    pub case_id: String,
    pub action: Action,
    /// State when the card was made. If the PC differs later, nothing is changed.
    pub expected: Value,
    pub card: Card,
    /// Hash over the action and expected state. The user's yes carries it back,
    /// so a yes can never apply to a different change.
    pub fingerprint: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeState {
    /// Backup saved, change not confirmed yet. Seen after a crash.
    Started,
    Applied,
    Failed,
    Undone,
}

/// Record of one change. Holds the backup.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub id: String,
    pub case_id: String,
    pub time: u64,
    pub action: Action,
    pub card: Card,
    pub before: Value,
    pub after: Value,
    pub state: ChangeState,
}

impl Change {
    pub fn can_undo(&self) -> bool {
        self.action.setting().is_some()
            && matches!(self.state, ChangeState::Applied | ChangeState::Started)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum GateError {
    NotAllowed(String),
    NotApproved,
    Unexpected {
        expected: String,
        found: String,
    },
    BackupFailed(String),
    NotSupported,
    Pc(PcError),
    /// The write reported success but the PC shows something else.
    DidNotStick {
        restored: bool,
    },
    ChangedSince {
        found: String,
    },
    NothingToUndo,
}

impl std::fmt::Display for GateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GateError::NotAllowed(s) => write!(f, "That change is not allowed: {s}."),
            GateError::NotApproved => write!(f, "That change was not approved, so nothing was done."),
            GateError::Unexpected { expected, found } => write!(f, "I stopped before changing anything. I expected \"{expected}\" but found \"{found}\", so something else changed it in the meantime."),
            GateError::BackupFailed(s) => write!(f, "I could not save a safe backup, so I changed nothing ({s})."),
            GateError::NotSupported => write!(f, "I can't make that change on this system yet."),
            GateError::Pc(PcError::PermissionDeclined) => write!(f, "The administrator permission was declined, so nothing was changed."),
            GateError::Pc(e) => write!(f, "The change did not work: {e}."),
            GateError::DidNotStick { restored: true } => write!(f, "The change did not take effect, so I put the original setting back."),
            GateError::DidNotStick { restored: false } => write!(f, "The change did not take effect as expected, and I could not confirm the original setting. Please check it."),
            GateError::ChangedSince { found } => write!(f, "I did not undo this, because the setting was changed again afterwards. It is now \"{found}\", and undoing would erase that newer change."),
            GateError::NothingToUndo => write!(f, "There is nothing to undo for this change."),
        }
    }
}

pub struct Gate {
    pc: Arc<dyn Pc>,
    store: Arc<Store>,
}

fn fingerprint(id: &str, action: &Action, expected: &Value) -> String {
    let text = json!([id, action, expected]).to_string();
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl Gate {
    pub fn new(pc: Arc<dyn Pc>, store: Arc<Store>) -> Self {
        Self { pc, store }
    }

    fn log(&self, kind: &str, v: Value) -> Result<(), GateError> {
        self.store
            .log(kind, v)
            .map_err(|e| GateError::BackupFailed(format!("log: {e}")))
    }

    fn current(&self, action: &Action) -> Result<Value, GateError> {
        match action.setting() {
            Some(s) => self.pc.read(s).map_err(GateError::Pc),
            None => Ok(Value::Null),
        }
    }

    /// Prepares a change for the user to look at. Changes nothing.
    pub fn propose(&self, case_id: &str, action: Action) -> Result<Proposal, GateError> {
        action.check_proposal().map_err(GateError::NotAllowed)?;
        if !self.pc.supports(&action) {
            return Err(GateError::NotSupported);
        }
        let expected = self.current(&action)?;
        if let Action::Set { value, .. } = &action {
            if *value == expected {
                return Err(GateError::NotAllowed("it is already set that way".into()));
            }
        }
        let id = crate::new_id();
        let p = Proposal {
            fingerprint: fingerprint(&id, &action, &expected),
            card: action.card(&expected),
            id,
            case_id: case_id.into(),
            action,
            expected,
        };
        self.log("proposed", json!(p))?;
        Ok(p)
    }

    /// Makes the change. `approved` is the fingerprint that came back from the
    /// approval button. Taking the proposal by value means one yes is used once.
    pub fn apply(&self, p: Proposal, approved: &str) -> Result<Change, GateError> {
        if approved != p.fingerprint || fingerprint(&p.id, &p.action, &p.expected) != p.fingerprint
        {
            let _ = self.store.log("refused", json!({"proposal": p.id}));
            return Err(GateError::NotApproved);
        }
        p.action.check_proposal().map_err(GateError::NotAllowed)?;
        self.log(
            "approved",
            json!({"proposal": p.id, "fingerprint": p.fingerprint}),
        )?;

        let before = self.current(&p.action)?;
        if before != p.expected {
            let s = p.action.setting();
            let show = |v: &Value| s.map(|s| s.show(v)).unwrap_or_default();
            let e = GateError::Unexpected {
                expected: show(&p.expected),
                found: show(&before),
            };
            self.log("stopped", json!({"proposal": p.id, "why": e.to_string()}))?;
            return Err(e);
        }

        let after = match &p.action {
            Action::Set { value, .. } => value.clone(),
            _ => Value::Null,
        };
        let mut change = Change {
            id: crate::new_id(),
            case_id: p.case_id.clone(),
            time: crate::now_ms(),
            action: p.action.clone(),
            card: p.card.clone(),
            before,
            after,
            state: ChangeState::Started,
        };
        self.store
            .save_change(&change)
            .map_err(|e| GateError::BackupFailed(e.to_string()))?;
        match self.store.change(&change.id) {
            Ok(saved) if saved == change => {}
            Ok(_) => return Err(GateError::BackupFailed("the saved copy differs".into())),
            Err(e) => return Err(GateError::BackupFailed(e.to_string())),
        }

        let permit = Permit(());
        let result = match &p.action {
            Action::Set { setting, value } => {
                self.pc.write(&permit, setting, &change.before, value)
            }
            other => self.pc.run(&permit, other),
        };
        let outcome = self.settle(&permit, &change, result);
        change.state = match outcome {
            Ok(()) => ChangeState::Applied,
            // Not confirmed restored: keep the backup usable from the history.
            // After a timeout the change may still land. Undo stays possible for both.
            Err(GateError::DidNotStick { restored: false } | GateError::Pc(PcError::TimedOut)) => {
                ChangeState::Started
            }
            Err(_) => ChangeState::Failed,
        };
        // The change already happened (or was rolled back). A failed save here
        // must not hide that, and the record on disk still allows undo.
        let _ = self.store.save_change(&change);
        let _ = self.store.log(
            "change",
            json!({"change": change, "result": outcome.as_ref().map_err(|e| e.to_string()).err()}),
        );
        outcome.map(|_| change)
    }

    /// Reads the setting back. If it is neither as asked nor as before, tries
    /// to restore the original.
    fn settle(
        &self,
        permit: &Permit,
        change: &Change,
        result: Result<(), PcError>,
    ) -> Result<(), GateError> {
        let Some(setting) = change.action.setting() else {
            return result.map_err(GateError::Pc);
        };
        let now = self.pc.read(setting);
        if now.as_ref() == Ok(&change.after) {
            return Ok(());
        }
        if now.as_ref() == Ok(&change.before) {
            return Err(match result {
                Err(e) => GateError::Pc(e),
                Ok(()) => GateError::DidNotStick { restored: true },
            });
        }
        if let Ok(now) = &now {
            let _ = self.pc.write(permit, setting, now, &change.before);
        }
        let restored = self.pc.read(setting).as_ref() == Ok(&change.before);
        Err(GateError::DidNotStick { restored })
    }

    /// Puts the original back, unless the setting was changed again since.
    /// Pressing undo on that change is the user's approval for it.
    pub fn undo(&self, change_id: &str) -> Result<Change, GateError> {
        let mut change = self
            .store
            .change(change_id)
            .map_err(|_| GateError::NothingToUndo)?;
        if !change.can_undo() {
            return Err(GateError::NothingToUndo);
        }
        let setting = change
            .action
            .setting()
            .cloned()
            .ok_or(GateError::NothingToUndo)?;
        setting
            .check_shape(&change.before)
            .map_err(GateError::NotAllowed)?;
        let now = self.pc.read(&setting).map_err(GateError::Pc)?;
        if now != change.before {
            if now != change.after {
                let found = setting.show(&now);
                let _ = self
                    .store
                    .log("undo_stopped", json!({"change": change_id, "found": now}));
                return Err(GateError::ChangedSince { found });
            }
            self.pc
                .write(&Permit(()), &setting, &now, &change.before)
                .map_err(GateError::Pc)?;
            if self.pc.read(&setting).as_ref() != Ok(&change.before) {
                return Err(GateError::DidNotStick { restored: false });
            }
        }
        change.state = ChangeState::Undone;
        let _ = self.store.save_change(&change);
        let _ = self.store.log("undone", json!({"change": change_id}));
        Ok(change)
    }
}
