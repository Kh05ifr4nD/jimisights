//! Formal Verus transition specification for [`super::Controller`].
use vstd::prelude::*;

use super::model::{
	ActiveDevice, ConfigChannel, DeviceState, HostEnv, spec_apply_config_event,
	spec_compute_config_target, spec_compute_env_change, spec_extract_raw_coords,
	spec_is_same_sole,
};
use super::{
	CONFIG_RETRY_MAX, ConfigReport, ConfigSeq, Controller, DeviceGeneration, DeviceSnapshot,
	DriverEvent, Effect, PowerState,
};
use crate::geometry::spec_map_touch_point;
use crate::pointer::ActionPair;
use crate::protocol::{GestureParams, InputMode, TouchReport};

verus! {

pub(crate) open spec fn spec_active_device(ctrl: Controller) -> Option<DeviceGeneration> {
    match ctrl.device {
        DeviceState::Active(dev) => Some(dev.generation),
        DeviceState::Absent | DeviceState::Ambiguous => None,
    }
}

pub(crate) open spec fn spec_applied_gesture(ctrl: Controller) -> Option<GestureParams> {
    match ctrl.device {
        DeviceState::Active(dev) => dev.applied_gesture,
        DeviceState::Absent | DeviceState::Ambiguous => None,
    }
}

pub(crate) open spec fn spec_applied_mode(ctrl: Controller) -> Option<InputMode> {
    match ctrl.device {
        DeviceState::Active(dev) => dev.applied_mode,
        DeviceState::Absent | DeviceState::Ambiguous => None,
    }
}

pub(crate) open spec fn spec_desired_gesture(ctrl: Controller) -> GestureParams {
    GestureParams { rotation: ctrl.env.rotation, ..ctrl.env.base_gesture }
}

pub(crate) open spec fn spec_desired_mode(ctrl: Controller) -> InputMode {
    if spec_active_device(ctrl) is Some && !(ctrl.env.power is Sleeping) && ctrl.env.session_active
        && ctrl.env.access.post_event && ctrl.env.topology is Some && !ctrl.env.shutting_down {
        InputMode::MacTouch
    } else {
        InputMode::StandardHid
    }
}

pub(crate) open spec fn spec_in_flight(ctrl: Controller) -> Option<(ConfigReport, ConfigSeq)> {
    match ctrl.device {
        DeviceState::Active(
            ActiveDevice { channel: ConfigChannel::InFlight { report, seq }, .. },
        ) => Some((report, seq)),
        _ => None,
    }
}

pub(crate) open spec fn spec_is_converged(ctrl: Controller) -> bool {
    spec_applied_mode(ctrl) == Some(InputMode::MacTouch) && spec_applied_gesture(ctrl) == Some(
        spec_desired_gesture(ctrl),
    )
}

pub(crate) open spec fn spec_needs_timestamp(
    ctrl: Controller,
    generation: DeviceGeneration,
    report: TouchReport,
) -> bool {
    !ctrl.env.shutting_down && spec_active_device(ctrl) == Some(generation) && spec_desired_mode(
        ctrl,
    ) == InputMode::MacTouch && spec_is_converged(ctrl) && ctrl.env.power is Awake
        && ctrl.pointer.spec_needs_timestamp(report)
}

pub(crate) open spec fn spec_push_release(ctrl: Controller, effects: Seq<Effect>) -> (
    Controller,
    Seq<Effect>,
) {
    let (pointer, rel) = ctrl.pointer.spec_reset_on_disconnect();
    let next = Controller { pointer, ..ctrl };
    match rel {
        Some(act) => (next, effects.push(Effect::Pointer(act))),
        None => (next, effects),
    }
}

pub(crate) open spec fn spec_push_standard_fallback(
    next_seq: ConfigSeq,
    effects: Seq<Effect>,
    dev: ActiveDevice,
    allow_send: bool,
) -> (ConfigSeq, Seq<Effect>, Option<ConfigSeq>) {
    let eff1 = if dev.channel is RetryArmed {
        effects.push(Effect::CancelConfigRetry)
    } else {
        effects
    };
    if allow_send && dev.spec_needs_standard_fallback() {
        (
            next_seq.spec_next(),
            eff1.push(
                Effect::SendConfig {
                    generation: dev.generation,
                    report: ConfigReport::Mode(InputMode::StandardHid),
                    seq: next_seq,
                },
            ),
            Some(next_seq),
        )
    } else {
        (next_seq, eff1, None)
    }
}

pub(crate) open spec fn spec_retry_armed(ctrl: Controller) -> bool {
    match ctrl.device {
        DeviceState::Active(dev) => dev.channel is RetryArmed,
        DeviceState::Absent | DeviceState::Ambiguous => false,
    }
}

pub(crate) open spec fn spec_retry_count(ctrl: Controller) -> u8 {
    match ctrl.device {
        DeviceState::Active(dev) => dev.retry_count,
        DeviceState::Absent | DeviceState::Ambiguous => 0_u8,
    }
}

pub(crate) open spec fn spec_step(ctrl: Controller, event: DriverEvent) -> (
    Controller,
    Seq<Effect>,
) {
    match event {
        DriverEvent::AccessChanged { .. }
        | DriverEvent::DisplayChanged { .. }
        | DriverEvent::SessionChanged { .. } => spec_step_env_change(ctrl, event),
        DriverEvent::ConfigOutcome { .. }
        | DriverEvent::ConfigRetryTick
        | DriverEvent::ConfigTimerFailed => spec_step_config(ctrl, event),
        DriverEvent::DevicesChanged(snap) => spec_step_devices_changed(ctrl, snap),
        DriverEvent::PressFailed => {
            (Controller { pointer: ctrl.pointer.spec_cancel_press(), ..ctrl }, Seq::empty())
        },
        DriverEvent::Shutdown | DriverEvent::SystemDidWake | DriverEvent::SystemWillSleep => {
            spec_step_power(ctrl, event)
        },
        DriverEvent::TouchInput { generation, now_ms, report } => {
            spec_step_touch_input(ctrl, generation, report, now_ms)
        },
    }
}

pub(crate) open spec fn spec_step_config(ctrl: Controller, event: DriverEvent) -> (
    Controller,
    Seq<Effect>,
) {
    match ctrl.device {
        DeviceState::Active(dev) => {
            let (updated, retry_delay, run_sync) = spec_apply_config_event(
                dev,
                ctrl.env.shutting_down,
                ctrl.env.power is Sleeping,
                event,
            );
            let next_ctrl = Controller { device: DeviceState::Active(updated), ..ctrl };
            match retry_delay {
                Some(delay_ms) => (
                    next_ctrl,
                    Seq::empty().push(Effect::ArmConfigRetry { delay_ms }),
                ),
                None => {
                    if run_sync {
                        spec_sync_config(next_ctrl, Seq::empty())
                    } else {
                        (next_ctrl, Seq::empty())
                    }
                },
            }
        },
        DeviceState::Absent | DeviceState::Ambiguous => (ctrl, Seq::empty()),
    }
}

pub(crate) open spec fn spec_step_devices_changed(ctrl: Controller, snap: DeviceSnapshot) -> (
    Controller,
    Seq<Effect>,
) {
    if spec_is_same_sole(ctrl.device, snap) {
        (ctrl, Seq::empty())
    } else {
        let (after_rel, eff0) = spec_push_release(ctrl, Seq::empty());
        let (next_seq, eff1) = match after_rel.device {
            DeviceState::Active(old_dev) => {
                let (ns, eff_out, _) = spec_push_standard_fallback(
                    after_rel.next_seq,
                    eff0,
                    old_dev,
                    !after_rel.env.shutting_down && (snap is Ambiguous),
                );
                (ns, eff_out)
            },
            DeviceState::Absent | DeviceState::Ambiguous => (after_rel.next_seq, eff0),
        };
        match snap {
            DeviceSnapshot::Empty => {
                (Controller { device: DeviceState::Absent, next_seq, ..after_rel }, eff1)
            },
            DeviceSnapshot::Ambiguous => {
                (Controller { device: DeviceState::Ambiguous, next_seq, ..after_rel }, eff1)
            },
            DeviceSnapshot::Sole { generation } => {
                let installed = Controller {
                    device: DeviceState::Active(ActiveDevice::spec_fresh(generation)),
                    next_seq,
                    ..after_rel
                };
                spec_sync_config(installed, eff1)
            },
        }
    }
}

pub(crate) open spec fn spec_step_env_change(ctrl: Controller, event: DriverEvent) -> (
    Controller,
    Seq<Effect>,
) {
    match spec_compute_env_change(ctrl.env, event) {
        None => (ctrl, Seq::empty()),
        Some((new_env, need_release, clear_warn)) => {
            let (after_rel, eff0) = if need_release {
                spec_push_release(ctrl, Seq::empty())
            } else {
                (ctrl, Seq::empty())
            };
            let device = match after_rel.device {
                DeviceState::Active(dev) => DeviceState::Active(dev.spec_reset_retry(clear_warn)),
                other => other,
            };
            spec_sync_config(Controller { env: new_env, device, ..after_rel }, eff0)
        },
    }
}

pub(crate) open spec fn spec_step_power(ctrl: Controller, event: DriverEvent) -> (
    Controller,
    Seq<Effect>,
) {
    if (event is Shutdown) && ctrl.env.shutting_down {
        (ctrl, Seq::empty())
    } else {
        let (after_rel, eff0) = spec_push_release(ctrl, Seq::empty());
        match event {
            DriverEvent::Shutdown => {
                let env = HostEnv { shutting_down: true, ..after_rel.env };
                match after_rel.device {
                    DeviceState::Active(dev) => {
                        let (next_seq, eff1, _) = spec_push_standard_fallback(
                            after_rel.next_seq,
                            eff0,
                            dev,
                            true,
                        );
                        (
                            Controller {
                                env,
                                device: DeviceState::Active(dev.spec_into_idle()),
                                next_seq,
                                ..after_rel
                            },
                            eff1,
                        )
                    },
                    DeviceState::Absent | DeviceState::Ambiguous => {
                        (Controller { env, ..after_rel }, eff0)
                    },
                }
            },
            DriverEvent::SystemDidWake => {
                let env = HostEnv { power: PowerState::AwaitingNeutralAfterWake, ..after_rel.env };
                match after_rel.device {
                    DeviceState::Active(dev) => {
                        let (_, eff1, _) = spec_push_standard_fallback(
                            after_rel.next_seq,
                            eff0,
                            dev,
                            false,
                        );
                        spec_sync_config(
                            Controller {
                                env,
                                device: DeviceState::Active(dev.spec_after_wake()),
                                ..after_rel
                            },
                            eff1,
                        )
                    },
                    DeviceState::Absent | DeviceState::Ambiguous => {
                        (Controller { env, ..after_rel }, eff0)
                    },
                }
            },
            DriverEvent::SystemWillSleep => {
                let env = HostEnv { power: PowerState::Sleeping, ..after_rel.env };
                match after_rel.device {
                    DeviceState::Active(dev) => {
                        let (next_seq, eff1, sent) = spec_push_standard_fallback(
                            after_rel.next_seq,
                            eff0,
                            dev,
                            !after_rel.env.shutting_down,
                        );
                        (
                            Controller {
                                env,
                                device: DeviceState::Active(dev.spec_after_sleep(sent)),
                                next_seq,
                                ..after_rel
                            },
                            eff1,
                        )
                    },
                    DeviceState::Absent | DeviceState::Ambiguous => {
                        (Controller { env, ..after_rel }, eff0)
                    },
                }
            },
            _ => (ctrl, Seq::empty()),
        }
    }
}

pub(crate) open spec fn spec_step_touch_input(
    ctrl: Controller,
    generation: DeviceGeneration,
    report: TouchReport,
    now_ms: u64,
) -> (Controller, Seq<Effect>) {
    match ctrl.device {
        DeviceState::Active(dev) => {
            if ctrl.env.shutting_down || dev.generation != generation || spec_desired_mode(ctrl)
                != InputMode::MacTouch || !spec_is_converged(ctrl) {
                (ctrl, Seq::empty())
            } else {
                match ctrl.env.power {
                    PowerState::Sleeping => (ctrl, Seq::empty()),
                    PowerState::AwaitingNeutralAfterWake => {
                        if report matches TouchReport::Pointer { button: None, .. } {
                            (
                                Controller {
                                    env: HostEnv { power: PowerState::Awake, ..ctrl.env },
                                    ..ctrl
                                },
                                Seq::empty(),
                            )
                        } else {
                            (ctrl, Seq::empty())
                        }
                    },
                    PowerState::Awake => {
                        if (report is FocusUnderCursor) && !ctrl.env.access.accessibility {
                            (ctrl, Seq::empty())
                        } else {
                            match ctrl.env.topology {
                                None => (ctrl, Seq::empty()),
                                Some(topology) => {
                                    let (raw_x, raw_y) = spec_extract_raw_coords(report);
                                    let point = spec_map_touch_point(topology, raw_x, raw_y);
                                    let (pointer, pair) = ctrl.pointer.spec_step(
                                        report,
                                        point,
                                        now_ms,
                                    );
                                    let effects = match pair {
                                        ActionPair::None => Seq::empty(),
                                        ActionPair::One(act) => {
                                            Seq::empty().push(Effect::Pointer(act))
                                        },
                                        ActionPair::Two(first, second) => Seq::empty().push(
                                            Effect::Pointer(first),
                                        ).push(Effect::Pointer(second)),
                                    };
                                    (Controller { pointer, ..ctrl }, effects)
                                },
                            }
                        }
                    },
                }
            }
        },
        DeviceState::Absent | DeviceState::Ambiguous => (ctrl, Seq::empty()),
    }
}

pub(crate) open spec fn spec_sync_config(ctrl: Controller, effects: Seq<Effect>) -> (
    Controller,
    Seq<Effect>,
) {
    if ctrl.env.shutting_down {
        (ctrl, effects)
    } else {
        match ctrl.device {
            DeviceState::Absent | DeviceState::Ambiguous => (ctrl, effects),
            DeviceState::Active(dev) => {
                let target = spec_compute_config_target(
                    dev,
                    spec_desired_mode(ctrl),
                    spec_desired_gesture(ctrl),
                );
                let (dev_after, next_seq, eff_after) = match target {
                    Some(rep) => {
                        if dev.spec_is_same_in_flight(rep) {
                            (dev, ctrl.next_seq, effects)
                        } else {
                            let eff1 = if dev.channel is RetryArmed {
                                effects.push(Effect::CancelConfigRetry)
                            } else {
                                effects
                            };
                            let seq = ctrl.next_seq;
                            let dev1 = ActiveDevice {
                                channel: ConfigChannel::InFlight { report: rep, seq },
                                ..dev
                            };
                            let eff2 = eff1.push(
                                Effect::SendConfig { generation: dev.generation, report: rep, seq },
                            );
                            (dev1, seq.spec_next(), eff2)
                        }
                    },
                    None => {
                        let eff1 = if dev.channel is RetryArmed {
                            effects.push(Effect::CancelConfigRetry)
                        } else {
                            effects
                        };
                        (dev.spec_into_idle(), ctrl.next_seq, eff1)
                    },
                };
                let (dev_final, eff_final) = if !ctrl.env.access.post_event
                    && !dev_after.warned_no_post_event {
                    (
                        ActiveDevice { warned_no_post_event: true, ..dev_after },
                        eff_after.push(Effect::WarnNoPostEventAccess),
                    )
                } else {
                    (dev_after, eff_after)
                };
                (Controller { device: DeviceState::Active(dev_final), next_seq, ..ctrl }, eff_final)
            },
        }
    }
}

pub(crate) open spec fn spec_wf(ctrl: Controller) -> bool {
    (spec_active_device(ctrl) is Some ==> spec_retry_count(ctrl) <= CONFIG_RETRY_MAX) && ((
    ctrl.env.shutting_down || ctrl.env.power is Sleeping) ==> !spec_retry_armed(ctrl)) && ((
    spec_active_device(ctrl) is None || ctrl.env.shutting_down || ctrl.env.power is Sleeping
        || !ctrl.env.session_active || !ctrl.env.access.post_event || ctrl.env.topology is None)
        ==> ctrl.pointer.is_idle())
}

} // verus!
