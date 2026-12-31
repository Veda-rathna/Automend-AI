//! What AutoMend can ask of a PC. Real systems and the practice PC both
//! implement [`Pc`].

use crate::action::{Action, Setting};
use crate::gate::Permit;
use crate::parts::Part;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Read-only looks and tests. None of these changes a setting.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "check", rename_all = "snake_case")]
pub enum Check {
    SystemInfo,
    Internet,
    Proxy,
    Dns,
    Audio,
    /// Plays a quiet tone on one speaker (0 = front left) and measures every
    /// speaker level. Can be heard, so the user is asked first.
    SpeakerTone {
        channel: u8,
    },
    /// Measures speaker levels of whatever is playing now.
    SpeakerLevels,
    Equalizer,
    Performance,
    StartupApps,
    DiskHealth,
    RecentUpdates,
    SystemErrors,
    Battery,
    /// Crashes, sudden power losses and faults the hardware itself reported.
    HardwareErrors,
    /// Parts that the system lists with a problem.
    ProblemDevices,
    Printers,
    Bluetooth,
    /// Parts that matter for an upgrade.
    Specs,
}

impl Check {
    pub fn label(&self) -> &'static str {
        match self {
            Check::SystemInfo => "Looking at your PC model and system",
            Check::Internet => "Testing the internet connection",
            Check::Proxy => "Checking the proxy setting",
            Check::Dns => "Checking the address lookup (DNS)",
            Check::Audio => "Checking the sound output",
            Check::SpeakerTone { .. } => "Playing a short test tone and measuring it",
            Check::SpeakerLevels => "Measuring the level of each speaker",
            Check::Equalizer => "Looking for an equalizer",
            Check::Performance => "Measuring processor, memory and storage use",
            Check::StartupApps => "Listing apps that open when you sign in",
            Check::DiskHealth => "Checking the health of your drives",
            Check::RecentUpdates => "Looking at recent Windows updates",
            Check::SystemErrors => "Reading recent system errors",
            Check::Battery => "Measuring how worn the battery is",
            Check::HardwareErrors => "Looking for crashes and hardware faults",
            Check::ProblemDevices => "Looking for parts that report a problem",
            Check::Printers => "Checking your printers",
            Check::Bluetooth => "Checking Bluetooth",
            Check::Specs => "Reading memory, drives and graphics",
        }
    }

    /// Things the user can hear or see need a heads-up first.
    pub fn heads_up(&self) -> Option<&'static str> {
        match self {
            Check::SpeakerTone { .. } => {
                Some("I'd like to play a quiet test tone for about two seconds. Take off your headphones if the volume is high.")
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PcError {
    /// This system or PC cannot do it.
    NotAvailable(String),
    /// The user said no to the system's permission prompt.
    PermissionDeclined,
    Stopped,
    TimedOut,
    Failed(String),
}

impl std::fmt::Display for PcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PcError::NotAvailable(s) => write!(f, "not available on this PC: {s}"),
            PcError::PermissionDeclined => write!(f, "the administrator permission was declined"),
            PcError::Stopped => write!(f, "stopped by you"),
            PcError::TimedOut => write!(f, "it took too long, so it was stopped"),
            PcError::Failed(s) => write!(f, "{s}"),
        }
    }
}

pub type PcResult<T> = Result<T, PcError>;

/// The stop button.
#[derive(Clone, Default)]
pub struct Stop(Arc<AtomicBool>);

impl Stop {
    pub fn set(&self) {
        self.0.store(true, Ordering::SeqCst)
    }
    pub fn clear(&self) {
        self.0.store(false, Ordering::SeqCst)
    }
    pub fn is_set(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

pub trait Pc: Send + Sync {
    fn check(&self, check: &Check, stop: &Stop) -> PcResult<Value>;
    fn read(&self, setting: &Setting) -> PcResult<Value>;
    /// The parts inside the PC. External devices are left out.
    fn parts(&self, stop: &Stop) -> PcResult<Vec<Part>>;
    /// True when this system has a way to do the action.
    fn supports(&self, action: &Action) -> bool;

    /// Changes a setting. `expected` is checked again right before the write.
    /// Cannot be called without a permit, which only the gate can create.
    fn write(
        &self,
        permit: &Permit,
        setting: &Setting,
        expected: &Value,
        value: &Value,
    ) -> PcResult<()>;
    /// Runs a one-shot action that has no setting behind it.
    fn run(&self, permit: &Permit, action: &Action) -> PcResult<()>;
}
