//! Verified Sans-IO driver controller coordinating HID configuration, power state, permissions, display topology, and pointer synthesis.
#[path = "driver_model.rs"]
mod model;
#[cfg(verus_only)]
#[path = "driver_proofs.rs"]
pub mod proofs;
#[cfg(verus_only)]
#[path = "driver_spec.rs"]
mod spec;

#[cfg(not(verus_only))]
use vstd::prelude::verus;
#[cfg(verus_only)]
use vstd::prelude::*;

use self::model::{
	ActiveDevice, ConfigChannel, DeviceState, HostEnv, apply_config_event, compute_config_target,
	compute_env_change, extract_raw_coords, is_same_sole, next_nonzero_u64, option_gesture_eq,
	option_mode_eq, same_mode,
};
use crate::geometry::{DisplayTopology, map_touch_point};
use crate::pointer::{Action, ActionPair, StateMachine};
use crate::protocol::{GestureParams, InputMode, Rotation, TouchReport};

verus! {

/// Maximum consecutive configuration report retry attempts before halting backoff.
pub const CONFIG_RETRY_MAX: u8 = 5;

/// Maximum number of host effects emitted atomically by a single controller step.
pub const EFFECT_BATCH_CAPACITY: usize = 5;

/// Snapshot of `macOS` TCC permission states required for event synthesis and window focus.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AccessState {
    /// Whether `CoreGraphics` synthetic HID event posting is authorized.
    pub post_event: bool,
    /// Whether `Accessibility` API window focusing is authorized.
    pub accessibility: bool,
}

/// Firmware configuration feature report issued by [`Controller`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigReport {
    /// Gesture parameter feature report (`0x1C`).
    Gesture(GestureParams),
    /// Input mode feature report (`0x21`).
    Mode(InputMode),
}

/// Non-zero monotonically advancing sequence identifier tagging each configuration report.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ConfigSeq(u64);

impl ConfigSeq {
    pub(crate) const fn equals(self, other: Self) -> (equal: bool)
        ensures
            equal == (self == other),
        no_unwind
    {
        self.0 == other.0
    }

    /// Returns the initial non-zero configuration sequence (`1`).
    #[must_use]
    pub const fn initial() -> (seq: Self)
        ensures
            seq == Self::spec_initial(),
            seq.spec_raw() == 1,
        no_unwind
    {
        Self(1_u64)
    }

    /// Advances to the next non-zero configuration sequence, wrapping `u64::MAX` back to `1`.
    #[must_use]
    pub const fn next(self) -> (next: Self)
        ensures
            next == self.spec_next(),
            next.spec_raw() >= 1,
        no_unwind
    {
        proof {
            use_type_invariant(self);
        }
        Self(next_nonzero_u64(self.0))
    }

    /// Returns the underlying non-zero sequence number.
    #[must_use]
    pub const fn raw(self) -> (val: u64)
        ensures
            val == self.spec_raw(),
            val >= 1,
        no_unwind
    {
        proof {
            use_type_invariant(self);
        }
        self.0
    }

    pub closed spec fn spec_initial() -> Self {
        Self(1_u64)
    }

    pub closed spec fn spec_next(self) -> Self {
        Self(model::spec_next_nonzero_u64(self.0))
    }

    pub closed spec fn spec_raw(self) -> u64 {
        self.0
    }

    #[verifier::type_invariant]
    closed spec fn wf(self) -> bool {
        self.0 >= 1
    }
}

/// Verified Sans-IO driver controller coordinating HID configuration, power, permissions, display topology, and pointer state.
#[derive(Debug, Eq, PartialEq)]
pub struct Controller {
    pub(crate) env: HostEnv,
    pub(crate) device: DeviceState,
    pub(crate) next_seq: ConfigSeq,
    pub(crate) pointer: StateMachine,
}

impl Controller {
    /// Returns the generation of the currently active sole touch device, if any.
    #[must_use]
    pub const fn active_device(&self) -> (active: Option<DeviceGeneration>)
        ensures
            active == self.spec_active_device(),
        no_unwind
    {
        match self.device {
            DeviceState::Active(dev) => Some(dev.generation),
            DeviceState::Absent | DeviceState::Ambiguous => None,
        }
    }

    const fn desired_gesture(&self) -> (params: GestureParams)
        ensures
            params == spec::spec_desired_gesture(*self),
        no_unwind
    {
        GestureParams { rotation: self.env.rotation, ..self.env.base_gesture }
    }

    /// Returns the controller's target HID input mode under current host conditions.
    #[must_use]
    pub const fn desired_mode(&self) -> (mode: InputMode)
        ensures
            mode == self.spec_desired_mode(),
        no_unwind
    {
        if matches!(self.device, DeviceState::Active(_))
            && !matches!(self.env.power, PowerState::Sleeping) && self.env.session_active
            && self.env.access.post_event && self.env.topology.is_some()
            && !self.env.shutting_down {
            InputMode::MacTouch
        } else {
            InputMode::StandardHid
        }
    }

    const fn is_converged(&self, dev: ActiveDevice) -> (converged: bool)
        ensures
            converged == (dev.applied_mode == Some(InputMode::MacTouch) && dev.applied_gesture
                == Some(spec::spec_desired_gesture(*self))),
        no_unwind
    {
        option_mode_eq(dev.applied_mode, InputMode::MacTouch) && option_gesture_eq(
            dev.applied_gesture,
            self.desired_gesture(),
        )
    }

    /// Returns whether the controller has entered its terminal shutdown state.
    #[must_use]
    pub const fn is_shutting_down(&self) -> (shutting_down: bool)
        ensures
            shutting_down == self.spec_shutting_down(),
        no_unwind
    {
        self.env.shutting_down
    }

    /// Returns whether stepping `TouchInput { generation, report, .. }` will inspect `now_ms`.
    #[must_use]
    pub const fn needs_timestamp(
        &self,
        generation: DeviceGeneration,
        report: TouchReport,
    ) -> (needed: bool)
        ensures
            needed == self.spec_needs_timestamp(generation, report),
        no_unwind
    {
        let DeviceState::Active(dev) = self.device else {
            return false;
        };
        !self.env.shutting_down && dev.generation.0 == generation.0 && same_mode(
            self.desired_mode(),
            InputMode::MacTouch,
        ) && self.is_converged(dev) && matches!(self.env.power, PowerState::Awake)
            && self.pointer.needs_timestamp(report)
    }

    /// Creates a fresh controller with fail-closed initial environment assumptions.
    #[must_use]
    pub const fn new(base_gesture: GestureParams) -> (controller: Self)
        ensures
            controller == Self::spec_new(base_gesture),
            controller.spec_active_device() is None,
            controller.spec_desired_mode() == InputMode::StandardHid,
            controller.spec_pointer().is_idle(),
            !controller.spec_shutting_down(),
        no_unwind
    {
        Self {
            env: HostEnv::initial(base_gesture),
            device: DeviceState::Absent,
            next_seq: ConfigSeq::initial(),
            pointer: StateMachine::new(),
        }
    }

    const fn push_release(&mut self, batch: &mut EffectBatch)
        requires
            old(batch).spec_len() < EFFECT_BATCH_CAPACITY,
        ensures
            (*final(self), final(batch).spec_seq()) == spec::spec_push_release(
                *old(self),
                old(batch).spec_seq(),
            ),
            final(self).pointer.is_idle(),
            final(self).env == old(self).env,
            final(self).device == old(self).device,
            final(self).next_seq == old(self).next_seq,
            final(batch).spec_len() <= old(batch).spec_len() + 1,
        no_unwind
    {
        proof {
            use_type_invariant(&*self);
        }
        if let Some(rel) = self.pointer.reset_on_disconnect() {
            batch.push(Effect::Pointer(rel));
        }
    }

    const fn push_standard_fallback(
        &mut self,
        batch: &mut EffectBatch,
        dev: ActiveDevice,
        allow_send: bool,
    ) -> (sent: Option<ConfigSeq>)
        requires
            old(batch).spec_len() <= 3,
        ensures
            final(self).env == old(self).env,
            final(self).device == old(self).device,
            final(self).pointer == old(self).pointer,
            (final(self).next_seq, final(batch).spec_seq(), sent)
                == spec::spec_push_standard_fallback(
                old(self).next_seq,
                old(batch).spec_seq(),
                dev,
                allow_send,
            ),
            final(batch).spec_len() <= old(batch).spec_len() + 2,
        no_unwind
    {
        proof {
            use_type_invariant(&*self);
        }
        if matches!(dev.channel, ConfigChannel::RetryArmed) {
            batch.push(Effect::CancelConfigRetry);
        }
        if allow_send && dev.needs_standard_fallback() {
            let seq = self.next_seq;
            self.next_seq = seq.next();
            batch.push(
                Effect::SendConfig {
                    generation: dev.generation,
                    report: ConfigReport::Mode(InputMode::StandardHid),
                    seq,
                },
            );
            Some(seq)
        } else {
            None
        }
    }

    pub closed spec fn spec_active_device(self) -> Option<DeviceGeneration> {
        spec::spec_active_device(self)
    }

    pub closed spec fn spec_desired_mode(self) -> InputMode {
        spec::spec_desired_mode(self)
    }

    pub closed spec fn spec_needs_timestamp(
        self,
        generation: DeviceGeneration,
        report: TouchReport,
    ) -> bool {
        spec::spec_needs_timestamp(self, generation, report)
    }

    pub closed spec fn spec_new(base_gesture: GestureParams) -> Self {
        Self {
            env: HostEnv::spec_initial(base_gesture),
            device: DeviceState::Absent,
            next_seq: ConfigSeq::spec_initial(),
            pointer: StateMachine::spec_new(),
        }
    }

    pub closed spec fn spec_pointer(self) -> StateMachine {
        self.pointer
    }

    pub closed spec fn spec_shutting_down(self) -> bool {
        self.env.shutting_down
    }

    pub closed spec fn spec_step(self, event: DriverEvent) -> (Self, Seq<Effect>) {
        spec::spec_step(self, event)
    }

    /// Advances the controller by one host event and returns the ordered batch of effects to execute.
    pub const fn step(&mut self, event: DriverEvent) -> (batch: EffectBatch)
        ensures
            *final(self) == old(self).spec_step(event).0,
            batch.spec_seq() == old(self).spec_step(event).1,
        no_unwind
    {
        proof {
            use_type_invariant(&*self);
        }
        match event {
            DriverEvent::AccessChanged { .. }
            | DriverEvent::DisplayChanged { .. }
            | DriverEvent::SessionChanged { .. } => self.step_env_change(event),
            DriverEvent::ConfigOutcome { .. }
            | DriverEvent::ConfigRetryTick
            | DriverEvent::ConfigTimerFailed => self.step_config(event),
            DriverEvent::DevicesChanged(snap) => self.step_devices_changed(snap),
            DriverEvent::PressFailed => {
                self.pointer.cancel_press();
                EffectBatch::empty()
            },
            DriverEvent::Shutdown | DriverEvent::SystemDidWake | DriverEvent::SystemWillSleep => {
                self.step_power(event)
            },
            DriverEvent::TouchInput { generation, now_ms, report } => {
                self.step_touch_input(generation, report, now_ms)
            },
        }
    }

    const fn step_config(&mut self, event: DriverEvent) -> (batch: EffectBatch)
        requires
            matches!(
								event,
								DriverEvent::ConfigOutcome { .. }
										| DriverEvent::ConfigRetryTick
										| DriverEvent::ConfigTimerFailed
						),
        ensures
            *final(self) == spec::spec_step(*old(self), event).0,
            batch.spec_seq() == spec::spec_step(*old(self), event).1,
        no_unwind
    {
        proof {
            use_type_invariant(&*self);
        }
        let DeviceState::Active(dev) = self.device else {
            return EffectBatch::empty();
        };
        let (updated, retry_delay, run_sync) = apply_config_event(
            dev,
            self.env.shutting_down,
            matches!(self.env.power, PowerState::Sleeping),
            event,
        );
        self.device = DeviceState::Active(updated);
        let mut batch = EffectBatch::empty();
        if let Some(delay_ms) = retry_delay {
            batch.push(Effect::ArmConfigRetry { delay_ms });
        } else if run_sync {
            self.sync_config(&mut batch);
        }
        proof {
            assert(batch.spec_seq() =~= spec::spec_step(*old(self), event).1);
        }
        batch
    }

    const fn step_devices_changed(&mut self, snap: DeviceSnapshot) -> (batch: EffectBatch)
        ensures
            *final(self) == spec::spec_step_devices_changed(*old(self), snap).0,
            batch.spec_seq() == spec::spec_step_devices_changed(*old(self), snap).1,
        no_unwind
    {
        proof {
            use_type_invariant(&*self);
        }
        if is_same_sole(self.device, snap) {
            return EffectBatch::empty();
        }
        let mut batch = EffectBatch::empty();
        self.push_release(&mut batch);
        if let DeviceState::Active(old_dev) = self.device {
            let allow_send = !self.env.shutting_down && matches!(snap, DeviceSnapshot::Ambiguous);
            let _sent = self.push_standard_fallback(&mut batch, old_dev, allow_send);
        }
        match snap {
            DeviceSnapshot::Empty => self.device = DeviceState::Absent,
            DeviceSnapshot::Ambiguous => self.device = DeviceState::Ambiguous,
            DeviceSnapshot::Sole { generation } => {
                self.device = DeviceState::Active(ActiveDevice::fresh(generation));
                self.sync_config(&mut batch);
            },
        }
        proof {
            assert(batch.spec_seq() =~= spec::spec_step_devices_changed(*old(self), snap).1);
        }
        batch
    }

    const fn step_env_change(&mut self, event: DriverEvent) -> (batch: EffectBatch)
        requires
            matches!(
								event,
								DriverEvent::AccessChanged { .. }
										| DriverEvent::DisplayChanged { .. }
										| DriverEvent::SessionChanged { .. }
						),
        ensures
            *final(self) == spec::spec_step(*old(self), event).0,
            batch.spec_seq() == spec::spec_step(*old(self), event).1,
        no_unwind
    {
        proof {
            use_type_invariant(&*self);
        }
        let Some((new_env, need_release, clear_warn)) = compute_env_change(self.env, event) else {
            return EffectBatch::empty();
        };
        let mut batch = EffectBatch::empty();
        if need_release {
            self.push_release(&mut batch);
        }
        self.env = new_env;
        if let DeviceState::Active(dev) = self.device {
            self.device = DeviceState::Active(dev.reset_retry(clear_warn));
        }
        self.sync_config(&mut batch);
        batch
    }

    const fn step_power(&mut self, event: DriverEvent) -> (batch: EffectBatch)
        requires
            matches!(
								event,
								DriverEvent::Shutdown | DriverEvent::SystemDidWake | DriverEvent::SystemWillSleep
						),
        ensures
            *final(self) == spec::spec_step(*old(self), event).0,
            batch.spec_seq() == spec::spec_step(*old(self), event).1,
        no_unwind
    {
        proof {
            use_type_invariant(&*self);
        }
        if matches!(event, DriverEvent::Shutdown) && self.env.shutting_down {
            return EffectBatch::empty();
        }
        let mut batch = EffectBatch::empty();
        self.push_release(&mut batch);
        match event {
            DriverEvent::Shutdown => {
                if let DeviceState::Active(dev) = self.device {
                    let _sent = self.push_standard_fallback(&mut batch, dev, true);
                    self.device = DeviceState::Active(dev.into_idle());
                }
                self.env.shutting_down = true;
            },
            DriverEvent::SystemDidWake => {
                self.env.power = PowerState::AwaitingNeutralAfterWake;
                if let DeviceState::Active(dev) = self.device {
                    let _sent = self.push_standard_fallback(&mut batch, dev, false);
                    self.device = DeviceState::Active(dev.after_wake());
                    self.sync_config(&mut batch);
                }
            },
            DriverEvent::SystemWillSleep => {
                if let DeviceState::Active(dev) = self.device {
                    let sent = self.push_standard_fallback(
                        &mut batch,
                        dev,
                        !self.env.shutting_down,
                    );
                    self.device = DeviceState::Active(dev.after_sleep(sent));
                }
                self.env.power = PowerState::Sleeping;
            },
            DriverEvent::AccessChanged { .. }
            | DriverEvent::ConfigOutcome { .. }
            | DriverEvent::ConfigRetryTick
            | DriverEvent::ConfigTimerFailed
            | DriverEvent::DevicesChanged(_)
            | DriverEvent::DisplayChanged { .. }
            | DriverEvent::PressFailed
            | DriverEvent::SessionChanged { .. }
            | DriverEvent::TouchInput { .. } => {},
        }
        proof {
            assert(batch.spec_seq() =~= spec::spec_step(*old(self), event).1);
        }
        batch
    }

    const fn step_touch_input(
        &mut self,
        generation: DeviceGeneration,
        report: TouchReport,
        now_ms: u64,
    ) -> (batch: EffectBatch)
        ensures
            *final(self) == spec::spec_step_touch_input(*old(self), generation, report, now_ms).0,
            batch.spec_seq() == spec::spec_step_touch_input(
                *old(self),
                generation,
                report,
                now_ms,
            ).1,
        no_unwind
    {
        proof {
            use_type_invariant(&*self);
        }
        let DeviceState::Active(dev) = self.device else {
            return EffectBatch::empty();
        };
        if self.env.shutting_down || dev.generation.0 != generation.0 || !same_mode(
            self.desired_mode(),
            InputMode::MacTouch,
        ) || !self.is_converged(dev) {
            return EffectBatch::empty();
        }
        if matches!(self.env.power, PowerState::Sleeping) {
            return EffectBatch::empty();
        }
        if matches!(self.env.power, PowerState::AwaitingNeutralAfterWake) {
            if matches!(report, TouchReport::Pointer { button: None, .. }) {
                self.env.power = PowerState::Awake;
            }
            return EffectBatch::empty();
        }
        if matches!(report, TouchReport::FocusUnderCursor { .. })
            && !self.env.access.accessibility {
            return EffectBatch::empty();
        }
        let Some(topology) = self.env.topology else {
            return EffectBatch::empty();
        };
        let (raw_x, raw_y) = extract_raw_coords(report);
        let point = map_touch_point(topology, raw_x, raw_y);
        let pair = self.pointer.step(report, point, now_ms);
        let mut batch = EffectBatch::empty();
        match pair {
            ActionPair::None => {},
            ActionPair::One(act) => batch.push(Effect::Pointer(act)),
            ActionPair::Two(first, second) => {
                batch.push(Effect::Pointer(first));
                batch.push(Effect::Pointer(second));
            },
        }
        proof {
            assert(batch.spec_seq() =~= spec::spec_step_touch_input(
                *old(self),
                generation,
                report,
                now_ms,
            ).1);
        }
        batch
    }

    const fn sync_config(&mut self, batch: &mut EffectBatch)
        requires
            spec::spec_retry_armed(*old(self)) ==> old(batch).spec_len() <= 2,
            !spec::spec_retry_armed(*old(self)) ==> old(batch).spec_len() <= 3,
        ensures
            (*final(self), final(batch).spec_seq()) == spec::spec_sync_config(
                *old(self),
                old(batch).spec_seq(),
            ),
        no_unwind
    {
        proof {
            use_type_invariant(&*self);
        }
        if self.env.shutting_down {
            return;
        }
        let DeviceState::Active(mut dev) = self.device else {
            return;
        };
        let target = compute_config_target(dev, self.desired_mode(), self.desired_gesture());
        if let Some(rep) = target {
            if !dev.is_same_in_flight(rep) {
                batch.push_cancel_if_armed(dev.channel);
                let seq = self.next_seq;
                self.next_seq = seq.next();
                dev.channel = ConfigChannel::InFlight { report: rep, seq };
                batch.push(Effect::SendConfig { generation: dev.generation, report: rep, seq });
            }
        } else {
            batch.push_cancel_if_armed(dev.channel);
            dev = dev.into_idle();
        }
        if !self.env.access.post_event && !dev.warned_no_post_event {
            dev.warned_no_post_event = true;
            batch.push(Effect::WarnNoPostEventAccess);
        }
        proof {
            assert(batch.spec_seq() =~= spec::spec_sync_config(
                *old(self),
                old(batch).spec_seq(),
            ).1);
        }
        self.device = DeviceState::Active(dev);
    }

    #[verifier::type_invariant]
    closed spec fn wf(self) -> bool {
        spec::spec_wf(self)
    }
}

/// Non-zero monotonically advancing generation identifier assigned to each attached HID device instance.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeviceGeneration(u64);

impl DeviceGeneration {
    /// Returns whether two device generations are identical.
    #[must_use]
    pub const fn equals(self, other: Self) -> (equal: bool)
        ensures
            equal == (self == other),
        no_unwind
    {
        self.0 == other.0
    }

    /// Returns the initial non-zero device generation (`1`).
    #[must_use]
    pub const fn initial() -> (generation: Self)
        ensures
            generation == Self::spec_initial(),
            generation.spec_raw() == 1,
        no_unwind
    {
        Self(1_u64)
    }

    /// Advances to the next non-zero generation, wrapping `u64::MAX` back to `1`.
    #[must_use]
    pub const fn next(self) -> (next: Self)
        ensures
            next == self.spec_next(),
            next.spec_raw() >= 1,
        no_unwind
    {
        proof {
            use_type_invariant(self);
        }
        Self(next_nonzero_u64(self.0))
    }

    /// Returns the underlying non-zero generation value.
    #[must_use]
    pub const fn raw(self) -> (val: u64)
        ensures
            val == self.spec_raw(),
            val >= 1,
        no_unwind
    {
        proof {
            use_type_invariant(self);
        }
        self.0
    }

    pub closed spec fn spec_initial() -> Self {
        Self(1_u64)
    }

    pub closed spec fn spec_next(self) -> Self {
        Self(model::spec_next_nonzero_u64(self.0))
    }

    pub closed spec fn spec_raw(self) -> u64 {
        self.0
    }

    #[verifier::type_invariant]
    closed spec fn wf(self) -> bool {
        self.0 >= 1
    }
}

/// Authoritative snapshot of currently attached matching HID devices.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeviceSnapshot {
    /// Two or more matching devices are present; fail closed.
    Ambiguous,
    /// No valid matching device is attached.
    Empty,
    /// Exactly one valid matching device is attached with the given generation.
    Sole {
        /// Generation identifier assigned by the host to this device instance.
        generation: DeviceGeneration,
    },
}

/// Host event delivered to [`Controller::step`].
#[expect(
		clippy::module_name_repetitions,
		reason = "Public event enum retains established DriverEvent name"
)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DriverEvent {
    /// `CoreGraphics` or `Accessibility` TCC permission state changed.
    AccessChanged {
        /// Updated permission snapshot.
        access: AccessState,
    },
    /// Synchronous completion result for a previously emitted [`Effect::SendConfig`].
    ConfigOutcome {
        /// Target device generation.
        generation: DeviceGeneration,
        /// Whether the HID feature report write succeeded.
        ok: bool,
        /// Sequence number matching the in-flight configuration report.
        seq: ConfigSeq,
    },
    /// Backoff retry timer fired for a failed configuration report.
    ConfigRetryTick,
    /// Host failed to arm the configuration retry timer.
    ConfigTimerFailed,
    /// Authoritative HID device table snapshot changed.
    DevicesChanged(DeviceSnapshot),
    /// Display topology or panel rotation changed.
    DisplayChanged {
        /// Active display rotation quadrant.
        rotation: Rotation,
        /// Validated display topology, or `None` when no unique target display is online.
        topology: Option<DisplayTopology>,
    },
    /// Host failed to synthesize a `Press` event; cancel the unposted press locally.
    PressFailed,
    /// Console session active or screen lock state changed.
    SessionChanged {
        /// Whether the GUI console session is active and unlocked.
        active: bool,
    },
    /// Process shutdown requested.
    Shutdown,
    /// System woke from sleep; require neutral pointer contact before resuming input.
    SystemDidWake,
    /// System is entering sleep; release held buttons and fall back to standard HID.
    SystemWillSleep,
    /// Decoded touch input report received from `generation`.
    TouchInput {
        /// Device generation that produced the report.
        generation: DeviceGeneration,
        /// Monotonic host timestamp in milliseconds.
        now_ms: u64,
        /// Decoded touch report payload.
        report: TouchReport,
    },
}

/// Single host-side side effect emitted by [`Controller::step`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect {
    /// Arm the one-shot configuration retry timer with `delay_ms`.
    ArmConfigRetry {
        /// Retry delay in milliseconds.
        delay_ms: u64,
    },
    /// Disarm any armed configuration retry timer.
    CancelConfigRetry,
    /// Dispatch one synthesized pointer or window-focus action.
    Pointer(Action),
    /// Send a HID feature configuration report to `generation`.
    SendConfig {
        /// Target device generation.
        generation: DeviceGeneration,
        /// Firmware configuration report to encode and send.
        report: ConfigReport,
        /// Sequence number to echo back via [`DriverEvent::ConfigOutcome`].
        seq: ConfigSeq,
    },
    /// Log a one-time diagnostic warning that `PostEvent` permission is missing.
    WarnNoPostEventAccess,
}

/// Fixed-capacity ordered batch of host effects returned by [`Controller::step`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EffectBatch {
    items: [Option<Effect>; EFFECT_BATCH_CAPACITY],
    len: u8,
}

impl EffectBatch {
    /// Returns an empty effect batch.
    #[must_use]
    pub const fn empty() -> (batch: Self)
        ensures
            batch.spec_len() == 0,
            batch.spec_seq() =~= Seq::empty(),
        no_unwind
    {
        Self { items: [None, None, None, None, None], len: 0_u8 }
    }

    /// Returns the effect at `index`, or `None` when out of range.
    #[must_use]
    pub const fn get(&self, index: usize) -> (effect: Option<Effect>)
        ensures
            effect == self.spec_get(index as int),
            index < self.spec_len() ==> effect == Some(self.spec_seq()[index as int]),
            index >= self.spec_len() ==> effect is None,
        no_unwind
    {
        proof {
            use_type_invariant(self);
        }
        if index < self.len as usize {
            match index {
                0_usize => self.items[0_usize],
                1_usize => self.items[1_usize],
                2_usize => self.items[2_usize],
                3_usize => self.items[3_usize],
                4_usize => self.items[4_usize],
                _ => None,
            }
        } else {
            None
        }
    }

    /// Returns whether the batch contains no effects.
    #[must_use]
    pub const fn is_empty(&self) -> (empty: bool)
        ensures
            empty == (self.spec_len() == 0),
        no_unwind
    {
        self.len == 0_u8
    }

    /// Returns the number of effects stored in the batch.
    #[must_use]
    pub const fn len(&self) -> (len: usize)
        ensures
            len == self.spec_len(),
            len == self.spec_seq().len(),
            len <= EFFECT_BATCH_CAPACITY,
        no_unwind
    {
        proof {
            use_type_invariant(self);
        }
        self.len as usize
    }

    const fn push(&mut self, effect: Effect)
        requires
            old(self).spec_len() < EFFECT_BATCH_CAPACITY,
        ensures
            final(self).spec_len() == old(self).spec_len() + 1,
            final(self).spec_seq() =~= old(self).spec_seq().push(effect),
        no_unwind
    {
        proof {
            use_type_invariant(&*self);
        }
        let mut items = self.items;
        match self.len as usize {
            0_usize => items[0_usize] = Some(effect),
            1_usize => items[1_usize] = Some(effect),
            2_usize => items[2_usize] = Some(effect),
            3_usize => items[3_usize] = Some(effect),
            _ => items[4_usize] = Some(effect),
        }
        #[expect(clippy::arithmetic_side_effects, reason = "Verus verifies self.len < CAPACITY")]
        let next_len = self.len + 1_u8;
        let next_batch = Self { items, len: next_len };
        proof {
            assert(next_batch.spec_seq() =~= old(self).spec_seq().push(effect));
        }
        *self = next_batch;
    }

    const fn push_cancel_if_armed(&mut self, channel: ConfigChannel)
        requires
            (channel is RetryArmed) ==> old(self).spec_len() < EFFECT_BATCH_CAPACITY,
        ensures
            final(self).spec_len() == if channel is RetryArmed {
                old(self).spec_len() + 1
            } else {
                old(self).spec_len()
            },
            final(self).spec_seq() =~= if channel is RetryArmed {
                old(self).spec_seq().push(Effect::CancelConfigRetry)
            } else {
                old(self).spec_seq()
            },
        no_unwind
    {
        if matches!(channel, ConfigChannel::RetryArmed) {
            self.push(Effect::CancelConfigRetry);
        }
    }

    pub closed spec fn spec_get(self, index: int) -> Option<Effect> {
        if 0 <= index < self.len as int {
            self.items@[index]
        } else {
            None
        }
    }

    pub closed spec fn spec_len(self) -> int {
        self.len as int
    }

    pub open spec fn spec_seq(self) -> Seq<Effect> {
        Seq::new(self.spec_len() as nat, |idx: int| self.spec_get(idx).unwrap())
    }

    #[verifier::type_invariant]
    closed spec fn wf(self) -> bool {
        self.len as usize <= EFFECT_BATCH_CAPACITY && forall|idx: int|
            0 <= idx < self.len as int ==> (#[trigger] self.items@[idx]) is Some
    }
}

/// System power lifecycle state tracked by [`Controller`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PowerState {
    /// Normal active operation.
    Awake,
    /// Post-wake gate waiting for a neutral (no-button) pointer frame before resuming input.
    AwaitingNeutralAfterWake,
    /// System is asleep; input is suppressed and device falls back to standard HID.
    Sleeping,
}

#[cfg(verus_only)]
pub(crate) proof fn lemma_unfold_controller(ctrl: Controller)
    ensures
        ctrl.spec_active_device() == spec::spec_active_device(ctrl),
        ctrl.spec_desired_mode() == spec::spec_desired_mode(ctrl),
        ctrl.spec_pointer() == ctrl.pointer,
        ctrl.spec_shutting_down() == ctrl.env.shutting_down,
{
}

#[cfg(verus_only)]
pub(crate) proof fn lemma_unfold_spec_step(ctrl: Controller, event: DriverEvent)
    ensures
        ctrl.spec_step(event) == spec::spec_step(ctrl, event),
{
}

} // verus!
