//! Internal state types, pure transition helpers, and equality predicates for [`super::Controller`].
#[cfg(not(verus_only))]
use vstd::prelude::verus;
#[cfg(verus_only)]
use vstd::prelude::*;

use super::{
	AccessState, CONFIG_RETRY_MAX, ConfigReport, ConfigSeq, DeviceGeneration, DeviceSnapshot,
	DriverEvent, PowerState,
};
use crate::geometry::DisplayTopology;
use crate::protocol::{GestureParams, InputMode, Rotation, TouchReport};

verus! {

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ActiveDevice {
    pub(crate) generation: DeviceGeneration,
    pub(crate) applied_mode: Option<InputMode>,
    pub(crate) applied_gesture: Option<GestureParams>,
    pub(crate) channel: ConfigChannel,
    pub(crate) retry_count: u8,
    pub(crate) warned_no_post_event: bool,
}

impl ActiveDevice {
    pub(crate) const fn after_sleep(self, sent: Option<ConfigSeq>) -> (updated: Self)
        ensures
            updated == self.spec_after_sleep(sent),
        no_unwind
    {
        let channel = match sent {
            Some(seq) => ConfigChannel::InFlight {
                report: ConfigReport::Mode(InputMode::StandardHid),
                seq,
            },
            None => ConfigChannel::Idle,
        };
        Self { channel, retry_count: 0_u8, ..self }
    }

    pub(crate) const fn after_wake(self) -> (updated: Self)
        ensures
            updated == self.spec_after_wake(),
        no_unwind
    {
        Self {
            applied_mode: None,
            applied_gesture: None,
            channel: ConfigChannel::Idle,
            retry_count: 0_u8,
            ..self
        }
    }

    pub(crate) const fn apply_ack(self, report: ConfigReport) -> (updated: Self)
        ensures
            updated == self.spec_apply_ack(report),
        no_unwind
    {
        let (applied_mode, applied_gesture) = match report {
            ConfigReport::Mode(mode) => (Some(mode), None),
            ConfigReport::Gesture(params) => (self.applied_mode, Some(params)),
        };
        Self {
            applied_mode,
            applied_gesture,
            channel: ConfigChannel::Idle,
            retry_count: 0_u8,
            ..self
        }
    }

    pub(crate) const fn apply_nack(self, sleeping: bool) -> (res: (Self, Option<u64>))
        ensures
            res == self.spec_apply_nack(sleeping),
        no_unwind
    {
        if !sleeping && self.retry_count < CONFIG_RETRY_MAX {
            #[expect(
								clippy::arithmetic_side_effects,
								reason = "Verus verifies self.retry_count < CONFIG_RETRY_MAX"
						)]
            let next_count = self.retry_count + 1_u8;
            let updated = Self {
                channel: ConfigChannel::RetryArmed,
                retry_count: next_count,
                ..self
            };
            (updated, Some(retry_delay_ms(next_count)))
        } else {
            (Self { channel: ConfigChannel::Idle, ..self }, None)
        }
    }

    pub(crate) const fn fresh(generation: DeviceGeneration) -> (dev: Self)
        ensures
            dev == Self::spec_fresh(generation),
        no_unwind
    {
        Self {
            generation,
            applied_mode: None,
            applied_gesture: None,
            channel: ConfigChannel::Idle,
            retry_count: 0_u8,
            warned_no_post_event: false,
        }
    }

    pub(crate) const fn into_idle(self) -> (updated: Self)
        ensures
            updated == self.spec_into_idle(),
        no_unwind
    {
        Self { channel: ConfigChannel::Idle, retry_count: 0_u8, ..self }
    }

    pub(crate) const fn is_same_in_flight(self, rep: ConfigReport) -> (matched: bool)
        ensures
            matched == self.spec_is_same_in_flight(rep),
        no_unwind
    {
        match self.channel {
            ConfigChannel::InFlight { report: in_rep, .. } => same_config_report(in_rep, rep),
            ConfigChannel::Idle | ConfigChannel::RetryArmed => false,
        }
    }

    pub(crate) const fn needs_standard_fallback(self) -> (needed: bool)
        ensures
            needed == self.spec_needs_standard_fallback(),
        no_unwind
    {
        match self.applied_mode {
            Some(InputMode::StandardHid) => match self.channel {
                ConfigChannel::InFlight { report: ConfigReport::Mode(InputMode::StandardHid), .. }
                | ConfigChannel::Idle
                | ConfigChannel::RetryArmed => false,
                ConfigChannel::InFlight { .. } => true,
            },
            Some(InputMode::Mode1 | InputMode::Mode2 | InputMode::MacTouch) | None => true,
        }
    }

    pub(crate) const fn reset_retry(self, clear_warn: bool) -> (updated: Self)
        ensures
            updated == self.spec_reset_retry(clear_warn),
        no_unwind
    {
        let warned_no_post_event = !clear_warn && self.warned_no_post_event;
        Self { retry_count: 0_u8, warned_no_post_event, ..self }
    }

    pub(crate) open spec fn spec_after_sleep(self, sent: Option<ConfigSeq>) -> Self {
        let channel = match sent {
            Some(seq) => ConfigChannel::InFlight {
                report: ConfigReport::Mode(InputMode::StandardHid),
                seq,
            },
            None => ConfigChannel::Idle,
        };
        Self { channel, retry_count: 0_u8, ..self }
    }

    pub(crate) open spec fn spec_after_wake(self) -> Self {
        Self {
            applied_mode: None,
            applied_gesture: None,
            channel: ConfigChannel::Idle,
            retry_count: 0_u8,
            ..self
        }
    }

    pub(crate) open spec fn spec_apply_ack(self, report: ConfigReport) -> Self {
        let (applied_mode, applied_gesture) = match report {
            ConfigReport::Mode(mode) => (Some(mode), None),
            ConfigReport::Gesture(params) => (self.applied_mode, Some(params)),
        };
        Self {
            applied_mode,
            applied_gesture,
            channel: ConfigChannel::Idle,
            retry_count: 0_u8,
            ..self
        }
    }

    pub(crate) open spec fn spec_apply_nack(self, sleeping: bool) -> (Self, Option<u64>) {
        if !sleeping && self.retry_count < CONFIG_RETRY_MAX {
            let next_count = (self.retry_count + 1) as u8;
            (
                Self { channel: ConfigChannel::RetryArmed, retry_count: next_count, ..self },
                Some(spec_retry_delay_ms(next_count)),
            )
        } else {
            (Self { channel: ConfigChannel::Idle, ..self }, None)
        }
    }

    pub(crate) open spec fn spec_fresh(generation: DeviceGeneration) -> Self {
        Self {
            generation,
            applied_mode: None,
            applied_gesture: None,
            channel: ConfigChannel::Idle,
            retry_count: 0_u8,
            warned_no_post_event: false,
        }
    }

    pub(crate) open spec fn spec_into_idle(self) -> Self {
        Self { channel: ConfigChannel::Idle, retry_count: 0_u8, ..self }
    }

    pub(crate) open spec fn spec_is_same_in_flight(self, rep: ConfigReport) -> bool {
        match self.channel {
            ConfigChannel::InFlight { report: in_rep, .. } => in_rep == rep,
            ConfigChannel::Idle | ConfigChannel::RetryArmed => false,
        }
    }

    pub(crate) open spec fn spec_needs_standard_fallback(self) -> bool {
        match self.applied_mode {
            Some(InputMode::StandardHid) => match self.channel {
                ConfigChannel::InFlight { report: ConfigReport::Mode(InputMode::StandardHid), .. }
                | ConfigChannel::Idle
                | ConfigChannel::RetryArmed => false,
                ConfigChannel::InFlight { .. } => true,
            },
            _ => true,
        }
    }

    pub(crate) open spec fn spec_reset_retry(self, clear_warn: bool) -> Self {
        Self {
            retry_count: 0_u8,
            warned_no_post_event: !clear_warn && self.warned_no_post_event,
            ..self
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ConfigChannel {
    Idle,
    InFlight { report: ConfigReport, seq: ConfigSeq },
    RetryArmed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DeviceState {
    Absent,
    Active(ActiveDevice),
    Ambiguous,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct HostEnv {
    pub(crate) base_gesture: GestureParams,
    pub(crate) access: AccessState,
    pub(crate) session_active: bool,
    pub(crate) power: PowerState,
    pub(crate) topology: Option<DisplayTopology>,
    pub(crate) rotation: Rotation,
    pub(crate) shutting_down: bool,
}

impl HostEnv {
    pub(crate) const fn initial(base_gesture: GestureParams) -> (env: Self)
        ensures
            env == Self::spec_initial(base_gesture),
        no_unwind
    {
        Self {
            base_gesture,
            access: AccessState { post_event: false, accessibility: false },
            session_active: false,
            power: PowerState::Awake,
            topology: None,
            rotation: Rotation::Deg0,
            shutting_down: false,
        }
    }

    pub(crate) open spec fn spec_initial(base_gesture: GestureParams) -> Self {
        Self {
            base_gesture,
            access: AccessState { post_event: false, accessibility: false },
            session_active: false,
            power: PowerState::Awake,
            topology: None,
            rotation: Rotation::Deg0,
            shutting_down: false,
        }
    }
}

pub(crate) const fn apply_config_event(
    dev: ActiveDevice,
    shutting_down: bool,
    sleeping: bool,
    event: DriverEvent,
) -> (res: (ActiveDevice, Option<u64>, bool))
    ensures
        res == spec_apply_config_event(dev, shutting_down, sleeping, event),
    no_unwind
{
    match event {
        DriverEvent::ConfigOutcome { generation, ok, seq } => {
            if shutting_down {
                return (dev, None, false);
            }
            let ConfigChannel::InFlight { report, seq: in_seq } = dev.channel else {
                return (dev, None, false);
            };
            if !dev.generation.equals(generation) || !in_seq.equals(seq) {
                return (dev, None, false);
            }
            if ok {
                (dev.apply_ack(report), None, true)
            } else {
                let (updated, retry_delay) = dev.apply_nack(sleeping);
                (updated, retry_delay, false)
            }
        },
        DriverEvent::ConfigRetryTick => {
            if !shutting_down && !sleeping && matches!(dev.channel, ConfigChannel::RetryArmed) {
                (ActiveDevice { channel: ConfigChannel::Idle, ..dev }, None, true)
            } else {
                (dev, None, false)
            }
        },
        DriverEvent::ConfigTimerFailed => {
            if matches!(dev.channel, ConfigChannel::RetryArmed) {
                (ActiveDevice { channel: ConfigChannel::Idle, ..dev }, None, false)
            } else {
                (dev, None, false)
            }
        },
        DriverEvent::AccessChanged { .. }
        | DriverEvent::DevicesChanged(_)
        | DriverEvent::DisplayChanged { .. }
        | DriverEvent::PressFailed
        | DriverEvent::SessionChanged { .. }
        | DriverEvent::Shutdown
        | DriverEvent::SystemDidWake
        | DriverEvent::SystemWillSleep
        | DriverEvent::TouchInput { .. } => (dev, None, false),
    }
}

pub(crate) const fn compute_config_target(
    dev: ActiveDevice,
    want_mode: InputMode,
    want_gesture: GestureParams,
) -> (target: Option<ConfigReport>)
    ensures
        target == spec_compute_config_target(dev, want_mode, want_gesture),
    no_unwind
{
    if !option_mode_eq(dev.applied_mode, want_mode) {
        Some(ConfigReport::Mode(want_mode))
    } else if same_mode(want_mode, InputMode::MacTouch) && !option_gesture_eq(
        dev.applied_gesture,
        want_gesture,
    ) {
        Some(ConfigReport::Gesture(want_gesture))
    } else if same_mode(want_mode, InputMode::StandardHid)
        && matches!(
						dev.channel,
						ConfigChannel::InFlight {
								report: ConfigReport::Mode(InputMode::MacTouch) | ConfigReport::Gesture(_),
								..
						}
				) {
        Some(ConfigReport::Mode(InputMode::StandardHid))
    } else {
        None
    }
}

pub(crate) const fn compute_env_change(env: HostEnv, event: DriverEvent) -> (change: Option<
    (HostEnv, bool, bool),
>)
    ensures
        change == spec_compute_env_change(env, event),
    no_unwind
{
    match event {
        DriverEvent::AccessChanged { access } => {
            if access.post_event == env.access.post_event && access.accessibility
                == env.access.accessibility {
                None
            } else {
                Some((HostEnv { access, ..env }, !access.post_event, access.post_event))
            }
        },
        DriverEvent::DisplayChanged { rotation, topology } => {
            if option_topology_eq(env.topology, topology) && same_rotation(env.rotation, rotation) {
                None
            } else {
                Some((HostEnv { topology, rotation, ..env }, true, false))
            }
        },
        DriverEvent::SessionChanged { active } => {
            if active == env.session_active {
                None
            } else {
                Some((HostEnv { session_active: active, ..env }, !active, false))
            }
        },
        DriverEvent::ConfigOutcome { .. }
        | DriverEvent::ConfigRetryTick
        | DriverEvent::ConfigTimerFailed
        | DriverEvent::DevicesChanged(_)
        | DriverEvent::PressFailed
        | DriverEvent::Shutdown
        | DriverEvent::SystemDidWake
        | DriverEvent::SystemWillSleep
        | DriverEvent::TouchInput { .. } => None,
    }
}

pub(crate) const fn extract_raw_coords(report: TouchReport) -> (coords: (u16, u16))
    ensures
        coords == spec_extract_raw_coords(report),
    no_unwind
{
    match report {
        TouchReport::FocusUnderCursor { raw_x, raw_y }
        | TouchReport::Pointer { raw_x, raw_y, .. } => (raw_x, raw_y),
    }
}

pub(crate) const fn is_same_sole(device: DeviceState, snap: DeviceSnapshot) -> (same: bool)
    ensures
        same == spec_is_same_sole(device, snap),
    no_unwind
{
    match (device, snap) {
        (DeviceState::Active(dev), DeviceSnapshot::Sole { generation }) => {
            dev.generation.equals(generation)
        },
        _ => false,
    }
}

pub(crate) const fn next_nonzero_u64(val: u64) -> (next: u64)
    requires
        val >= 1,
    ensures
        next == spec_next_nonzero_u64(val),
        next >= 1,
    no_unwind
{
    if val == u64::MAX {
        1_u64
    } else {
        #[expect(clippy::arithmetic_side_effects, reason = "Verus verifies val < u64::MAX")]
        { val + 1_u64 }
    }
}

pub(crate) const fn option_gesture_eq(lhs: Option<GestureParams>, rhs: GestureParams) -> (equal:
    bool)
    ensures
        equal == (lhs == Some(rhs)),
    no_unwind
{
    match lhs {
        Some(val) => same_gesture(val, rhs),
        None => false,
    }
}

pub(crate) const fn option_mode_eq(lhs: Option<InputMode>, rhs: InputMode) -> (equal: bool)
    ensures
        equal == (lhs == Some(rhs)),
    no_unwind
{
    match lhs {
        Some(val) => same_mode(val, rhs),
        None => false,
    }
}

const fn option_topology_eq(lhs: Option<DisplayTopology>, rhs: Option<DisplayTopology>) -> (equal:
    bool)
    ensures
        equal == (lhs == rhs),
    no_unwind
{
    match (lhs, rhs) {
        (None, None) => true,
        (Some(left), Some(right)) => left.equals(right),
        _ => false,
    }
}

const fn retry_delay_ms(attempt: u8) -> (delay_ms: u64)
    ensures
        delay_ms == spec_retry_delay_ms(attempt),
        delay_ms >= 100,
        delay_ms <= 1_600,
    no_unwind
{
    match attempt {
        1_u8 => 100_u64,
        2_u8 => 200_u64,
        3_u8 => 400_u64,
        4_u8 => 800_u64,
        _ => 1_600_u64,
    }
}

const fn same_config_report(lhs: ConfigReport, rhs: ConfigReport) -> (equal: bool)
    ensures
        equal == (lhs == rhs),
    no_unwind
{
    match (lhs, rhs) {
        (ConfigReport::Mode(left), ConfigReport::Mode(right)) => same_mode(left, right),
        (ConfigReport::Gesture(left), ConfigReport::Gesture(right)) => same_gesture(left, right),
        _ => false,
    }
}

const fn same_gesture(lhs: GestureParams, rhs: GestureParams) -> (equal: bool)
    ensures
        equal == (lhs == rhs),
    no_unwind
{
    let flags_eq = lhs.flags.wire_byte() == rhs.flags.wire_byte();
    proof {
        if flags_eq {
            crate::protocol::GestureFlags::lemma_wire_byte_injective(lhs.flags, rhs.flags);
        }
    }
    flags_eq && lhs.drag_hold_time == rhs.drag_hold_time && lhs.single_finger_debounce
        == rhs.single_finger_debounce && lhs.gesture_debounce == rhs.gesture_debounce
        && same_rotation(lhs.rotation, rhs.rotation) && lhs.long_press_time == rhs.long_press_time
}

pub(crate) const fn same_mode(lhs: InputMode, rhs: InputMode) -> (equal: bool)
    ensures
        equal == (lhs == rhs),
    no_unwind
{
    matches!(
				(lhs, rhs),
				(InputMode::StandardHid, InputMode::StandardHid)
						| (InputMode::Mode1, InputMode::Mode1)
						| (InputMode::Mode2, InputMode::Mode2)
						| (InputMode::MacTouch, InputMode::MacTouch)
		)
}

const fn same_rotation(lhs: Rotation, rhs: Rotation) -> (equal: bool)
    ensures
        equal == (lhs == rhs),
    no_unwind
{
    matches!(
				(lhs, rhs),
				(Rotation::Deg0, Rotation::Deg0)
						| (Rotation::Deg90, Rotation::Deg90)
						| (Rotation::Deg180, Rotation::Deg180)
						| (Rotation::Deg270, Rotation::Deg270)
		)
}

pub(crate) open spec fn spec_apply_config_event(
    dev: ActiveDevice,
    shutting_down: bool,
    sleeping: bool,
    event: DriverEvent,
) -> (ActiveDevice, Option<u64>, bool) {
    match event {
        DriverEvent::ConfigOutcome { generation, ok, seq } => {
            if shutting_down {
                (dev, None, false)
            } else {
                match dev.channel {
                    ConfigChannel::InFlight { report, seq: in_seq } => {
                        if dev.generation == generation && in_seq == seq {
                            if ok {
                                (dev.spec_apply_ack(report), None, true)
                            } else {
                                let (updated, retry_delay) = dev.spec_apply_nack(sleeping);
                                (updated, retry_delay, false)
                            }
                        } else {
                            (dev, None, false)
                        }
                    },
                    ConfigChannel::Idle | ConfigChannel::RetryArmed => (dev, None, false),
                }
            }
        },
        DriverEvent::ConfigRetryTick => {
            if !shutting_down && !sleeping && dev.channel is RetryArmed {
                (ActiveDevice { channel: ConfigChannel::Idle, ..dev }, None, true)
            } else {
                (dev, None, false)
            }
        },
        DriverEvent::ConfigTimerFailed => {
            if dev.channel is RetryArmed {
                (ActiveDevice { channel: ConfigChannel::Idle, ..dev }, None, false)
            } else {
                (dev, None, false)
            }
        },
        _ => (dev, None, false),
    }
}

pub(crate) open spec fn spec_compute_config_target(
    dev: ActiveDevice,
    want_mode: InputMode,
    want_gesture: GestureParams,
) -> Option<ConfigReport> {
    if dev.applied_mode != Some(want_mode) {
        Some(ConfigReport::Mode(want_mode))
    } else if want_mode == InputMode::MacTouch && dev.applied_gesture != Some(want_gesture) {
        Some(ConfigReport::Gesture(want_gesture))
    } else if want_mode == InputMode::StandardHid && (match dev.channel {
        ConfigChannel::InFlight {
            report: ConfigReport::Mode(InputMode::MacTouch)
            | ConfigReport::Gesture(_),
            ..
        } => true,
        _ => false,
    }) {
        Some(ConfigReport::Mode(InputMode::StandardHid))
    } else {
        None
    }
}

pub(crate) open spec fn spec_compute_env_change(env: HostEnv, event: DriverEvent) -> Option<
    (HostEnv, bool, bool),
> {
    match event {
        DriverEvent::AccessChanged { access } => {
            if access == env.access {
                None
            } else {
                Some((HostEnv { access, ..env }, !access.post_event, access.post_event))
            }
        },
        DriverEvent::DisplayChanged { rotation, topology } => {
            if topology == env.topology && rotation == env.rotation {
                None
            } else {
                Some((HostEnv { topology, rotation, ..env }, true, false))
            }
        },
        DriverEvent::SessionChanged { active } => {
            if active == env.session_active {
                None
            } else {
                Some((HostEnv { session_active: active, ..env }, !active, false))
            }
        },
        DriverEvent::ConfigOutcome { .. }
        | DriverEvent::ConfigRetryTick
        | DriverEvent::ConfigTimerFailed
        | DriverEvent::DevicesChanged(_)
        | DriverEvent::PressFailed
        | DriverEvent::Shutdown
        | DriverEvent::SystemDidWake
        | DriverEvent::SystemWillSleep
        | DriverEvent::TouchInput { .. } => None,
    }
}

pub(crate) open spec fn spec_extract_raw_coords(report: TouchReport) -> (u16, u16) {
    match report {
        TouchReport::FocusUnderCursor { raw_x, raw_y }
        | TouchReport::Pointer { raw_x, raw_y, .. } => (raw_x, raw_y),
    }
}

pub(crate) open spec fn spec_is_same_sole(device: DeviceState, snap: DeviceSnapshot) -> bool {
    match (device, snap) {
        (DeviceState::Active(dev), DeviceSnapshot::Sole { generation }) => {
            dev.generation == generation
        },
        _ => false,
    }
}

pub(crate) open spec fn spec_next_nonzero_u64(val: u64) -> u64 {
    if val == u64::MAX {
        1_u64
    } else {
        (val + 1) as u64
    }
}

pub(crate) open spec fn spec_retry_delay_ms(attempt: u8) -> u64 {
    match attempt {
        1_u8 => 100_u64,
        2_u8 => 200_u64,
        3_u8 => 400_u64,
        4_u8 => 800_u64,
        _ => 1_600_u64,
    }
}

} // verus!
