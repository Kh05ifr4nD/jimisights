//! Verus safety, fail-closed, configuration ordering, wake gate, and button-balance proofs for [`super::Controller`].
use vstd::prelude::*;

use super::model::DeviceState;
use super::spec::{
	spec_active_device, spec_applied_gesture, spec_applied_mode, spec_desired_mode,
	spec_in_flight, spec_is_converged, spec_needs_timestamp, spec_push_release, spec_retry_armed,
	spec_retry_count, spec_sync_config, spec_wf,
};
use super::{
	CONFIG_RETRY_MAX, ConfigReport, ConfigSeq, Controller, DeviceGeneration, DeviceSnapshot,
	DriverEvent, Effect, PowerState, lemma_unfold_controller, lemma_unfold_spec_step,
};
use crate::geometry::spec_map_touch_point;
use crate::pointer::{
	Action, ActionPair, lemma_reset_button_balance_delta, lemma_reset_on_disconnect_spec,
	lemma_step_button_balance_delta, lemma_step_timestamp_noninterference, spec_action_pair_seq,
	spec_button_balance, spec_held_indicator,
};
use crate::protocol::{Button, InputMode, TouchReport};

verus! {

/// Proves [`Controller::spec_desired_mode`] selects `MacTouch` iff all activation guards hold.
pub(crate) proof fn lemma_desired_mode_iff(ctrl: Controller)
    ensures
        ctrl.spec_desired_mode() == InputMode::MacTouch <==> (spec_active_device(ctrl) is Some && !(
        ctrl.env.power is Sleeping) && ctrl.env.session_active && ctrl.env.access.post_event
            && ctrl.env.topology is Some && !ctrl.env.shutting_down),
        ctrl.spec_desired_mode() == InputMode::MacTouch || ctrl.spec_desired_mode()
            == InputMode::StandardHid,
{
    lemma_unfold_controller(ctrl);
}

/// Proves device change, sleep, wake, topology change, permission loss, session loss, and shutdown release any held button and leave pointer `Idle`.
pub(crate) proof fn lemma_disconnect_and_invalidation_release(ctrl: Controller, event: DriverEvent)
    requires
        match event {
            DriverEvent::DevicesChanged(DeviceSnapshot::Empty)
            | DriverEvent::DevicesChanged(DeviceSnapshot::Ambiguous)
            | DriverEvent::SystemWillSleep
            | DriverEvent::SystemDidWake => true,
            DriverEvent::DevicesChanged(DeviceSnapshot::Sole { generation }) => {
                spec_active_device(ctrl) != Some(generation)
            },
            DriverEvent::DisplayChanged { rotation, topology } => {
                topology != ctrl.env.topology || rotation != ctrl.env.rotation
            },
            DriverEvent::AccessChanged { access } => {
                !access.post_event && access != ctrl.env.access
            },
            DriverEvent::SessionChanged { active: false } => ctrl.env.session_active,
            DriverEvent::Shutdown => !ctrl.env.shutting_down,
            _ => false,
        },
    ensures
        ({
            let (next, effects) = ctrl.spec_step(event);
            next.spec_pointer().is_idle() && match ctrl.spec_pointer().spec_held_button() {
                Some(held) => effects.len() >= 1 && effects[0] == Effect::Pointer(
                    Action::Release {
                        button: held,
                        point: ctrl.spec_pointer().spec_last_point(),
                        click_count: ctrl.spec_pointer().spec_click_count_nz(),
                    },
                ),
                None => true,
            }
        }),
{
    lemma_unfold_controller(ctrl);
    lemma_unfold_spec_step(ctrl, event);
    let (next, effects) = ctrl.spec_step(event);
    lemma_unfold_controller(next);
    lemma_reset_on_disconnect_spec(ctrl.pointer);
    let (after_rel, eff0) = spec_push_release(ctrl, Seq::empty());
    assert(after_rel.pointer.is_idle());
    if eff0.len() >= 1 {
        assert(effects.len() >= 1 && effects[0] == eff0[0]);
    }
}

/// Proves that when desired mode stays `StandardHid`, no step emits `MacTouch`, `Gesture`, or any non-`Release` pointer action.
pub(crate) proof fn lemma_fail_closed_non_activation(ctrl: Controller, event: DriverEvent)
    requires
        spec_wf(ctrl),
        spec_desired_mode(ctrl) == InputMode::StandardHid,
        spec_desired_mode(ctrl.spec_step(event).0) == InputMode::StandardHid,
    ensures
        spec_effects_standard_only(ctrl.spec_step(event).1),
{
    broadcast use lemma_standard_only_push, lemma_sync_config_effects;

    lemma_unfold_controller(ctrl);
    lemma_unfold_spec_step(ctrl, event);
    let (next, _) = ctrl.spec_step(event);
    lemma_unfold_controller(next);
    lemma_reset_on_disconnect_spec(ctrl.pointer);
    assert(ctrl.pointer.is_idle());
    assert(spec_effects_standard_only(Seq::empty()));
}

/// Proves focus-under-cursor reports are completely suppressed without `Accessibility` permission.
pub(crate) proof fn lemma_focus_requires_accessibility(
    ctrl: Controller,
    generation: DeviceGeneration,
    raw_x: u16,
    raw_y: u16,
    now_ms: u64,
)
    requires
        !ctrl.env.access.accessibility,
    ensures
        ctrl.spec_step(
            DriverEvent::TouchInput {
                generation,
                now_ms,
                report: TouchReport::FocusUnderCursor { raw_x, raw_y },
            },
        ) == (ctrl, Seq::<Effect>::empty()),
{
    let event = DriverEvent::TouchInput {
        generation,
        now_ms,
        report: TouchReport::FocusUnderCursor { raw_x, raw_y },
    };
    lemma_unfold_controller(ctrl);
    lemma_unfold_spec_step(ctrl, event);
}

/// Proves `now_ms` has zero effect whenever [`Controller::spec_needs_timestamp`] is `false`.
pub(crate) proof fn lemma_needs_timestamp_noninterference(
    ctrl: Controller,
    generation: DeviceGeneration,
    report: TouchReport,
    first_ms: u64,
    second_ms: u64,
)
    requires
        !spec_needs_timestamp(ctrl, generation, report),
    ensures
        ctrl.spec_step(DriverEvent::TouchInput { generation, now_ms: first_ms, report })
            == ctrl.spec_step(DriverEvent::TouchInput { generation, now_ms: second_ms, report }),
{
    let ev1 = DriverEvent::TouchInput { generation, now_ms: first_ms, report };
    let ev2 = DriverEvent::TouchInput { generation, now_ms: second_ms, report };
    lemma_unfold_controller(ctrl);
    lemma_unfold_spec_step(ctrl, ev1);
    lemma_unfold_spec_step(ctrl, ev2);
    if !ctrl.env.shutting_down {
        if let DeviceState::Active(dev) = ctrl.device {
            if dev.generation == generation && spec_desired_mode(ctrl) == InputMode::MacTouch
                && spec_is_converged(ctrl) && ctrl.env.power is Awake {
                if let Some(topology) = ctrl.env.topology {
                    let (raw_x, raw_y) = match report {
                        TouchReport::FocusUnderCursor { raw_x, raw_y }
                        | TouchReport::Pointer { raw_x, raw_y, .. } => (raw_x, raw_y),
                    };
                    let point = spec_map_touch_point(topology, raw_x, raw_y);
                    lemma_step_timestamp_noninterference(
                        ctrl.pointer,
                        report,
                        point,
                        first_ms,
                        second_ms,
                    );
                }
            }
        }
    }
}

/// Proves unchanged display, permission, session, and same-generation device snapshots are exact no-ops preserving drags.
pub(crate) proof fn lemma_noop_events_preserve_drag(ctrl: Controller, event: DriverEvent)
    requires
        match event {
            DriverEvent::AccessChanged { access } => access == ctrl.env.access,
            DriverEvent::DevicesChanged(DeviceSnapshot::Sole { generation }) => {
                spec_active_device(ctrl) == Some(generation)
            },
            DriverEvent::DisplayChanged { rotation, topology } => {
                topology == ctrl.env.topology && rotation == ctrl.env.rotation
            },
            DriverEvent::SessionChanged { active } => active == ctrl.env.session_active,
            _ => false,
        },
    ensures
        ctrl.spec_step(event) == (ctrl, Seq::<Effect>::empty()),
{
    lemma_unfold_controller(ctrl);
    lemma_unfold_spec_step(ctrl, event);
}

/// Proves [`DriverEvent::Shutdown`] enters a terminal, idle, timer-free state and is strictly idempotent.
pub(crate) proof fn lemma_shutdown_idempotent(ctrl: Controller)
    requires
        spec_wf(ctrl),
    ensures
        ({
            let (after_first, _) = ctrl.spec_step(DriverEvent::Shutdown);
            after_first.spec_shutting_down() && after_first.spec_pointer().is_idle()
                && !spec_retry_armed(after_first) && after_first.spec_step(DriverEvent::Shutdown)
                == (after_first, Seq::<Effect>::empty())
        }),
{
    lemma_unfold_controller(ctrl);
    lemma_unfold_spec_step(ctrl, DriverEvent::Shutdown);
    let (after_first, _) = ctrl.spec_step(DriverEvent::Shutdown);
    lemma_unfold_controller(after_first);
    lemma_unfold_spec_step(after_first, DriverEvent::Shutdown);
    lemma_reset_on_disconnect_spec(ctrl.pointer);
}

/// Proves stale, mismatched-generation, or post-shutdown configuration outcomes are ignored.
pub(crate) proof fn lemma_stale_config_outcome_ignored(
    ctrl: Controller,
    generation: DeviceGeneration,
    seq: ConfigSeq,
    ok: bool,
)
    requires
        ctrl.env.shutting_down || spec_active_device(ctrl) != Some(generation)
            || match spec_in_flight(ctrl) {
            Some((_, in_seq)) => in_seq != seq,
            None => true,
        },
    ensures
        ctrl.spec_step(DriverEvent::ConfigOutcome { generation, ok, seq }) == (
            ctrl,
            Seq::<Effect>::empty(),
        ),
{
    let event = DriverEvent::ConfigOutcome { generation, ok, seq };
    lemma_unfold_controller(ctrl);
    lemma_unfold_spec_step(ctrl, event);
}

/// Proves an in-flight `MacTouch` or `Gesture` report still triggers a `StandardHid` fallback on sleep, shutdown, ambiguity, or guard loss.
pub(crate) proof fn lemma_standard_fallback_on_in_flight_mac_touch(
    ctrl: Controller,
    event: DriverEvent,
    generation: DeviceGeneration,
    in_report: ConfigReport,
    in_seq: ConfigSeq,
)
    requires
        spec_wf(ctrl),
        !ctrl.env.shutting_down,
        spec_active_device(ctrl) == Some(generation),
        spec_applied_mode(ctrl) == Some(InputMode::StandardHid),
        spec_in_flight(ctrl) == Some((in_report, in_seq)),
        matches!(in_report, ConfigReport::Mode(InputMode::MacTouch) | ConfigReport::Gesture(_)),
        match event {
            DriverEvent::SystemWillSleep
            | DriverEvent::Shutdown
            | DriverEvent::DevicesChanged(DeviceSnapshot::Ambiguous) => true,
            DriverEvent::AccessChanged { access } => {
                !access.post_event && access != ctrl.env.access
            },
            DriverEvent::SessionChanged { active: false } => ctrl.env.session_active,
            DriverEvent::DisplayChanged { topology: None, rotation } => {
                ctrl.env.topology is Some || rotation != ctrl.env.rotation
            },
            _ => false,
        },
    ensures
        ({
            let (_, effects) = ctrl.spec_step(event);
            exists|idx: int|
                0 <= idx < effects.len() && (#[trigger] effects[idx]) == Effect::SendConfig {
                    generation,
                    report: ConfigReport::Mode(InputMode::StandardHid),
                    seq: ctrl.next_seq,
                }
        }),
{
    lemma_unfold_controller(ctrl);
    lemma_unfold_spec_step(ctrl, event);
    let (next, effects) = ctrl.spec_step(event);
    lemma_unfold_controller(next);
    lemma_reset_on_disconnect_spec(ctrl.pointer);
    match event {
        DriverEvent::SystemWillSleep | DriverEvent::Shutdown | DriverEvent::DevicesChanged(_) => {
            assert(effects.len() >= 1);
            let last_idx = effects.len() - 1;
            assert(0 <= last_idx < effects.len());
            assert(effects[last_idx] == Effect::SendConfig {
                generation,
                report: ConfigReport::Mode(InputMode::StandardHid),
                seq: ctrl.next_seq,
            });
        },
        DriverEvent::AccessChanged { .. }
        | DriverEvent::SessionChanged { .. }
        | DriverEvent::DisplayChanged { .. } => {
            let send_idx = if ctrl.pointer.spec_held_button() is Some {
                1
            } else {
                0
            };
            assert(0 <= send_idx < effects.len());
            assert(effects[send_idx] == Effect::SendConfig {
                generation,
                report: ConfigReport::Mode(InputMode::StandardHid),
                seq: ctrl.next_seq,
            });
        },
        _ => {},
    }
}

/// Proves every controller step preserves exact per-button OS press/release balance (and `PressFailed` cancels an unposted press cleanly).
pub proof fn lemma_step_pointer_button_balance(ctrl: Controller, event: DriverEvent, button: Button)
    ensures
        ({
            let (next, effects) = ctrl.spec_step(event);
            if event is PressFailed {
                next.spec_pointer().is_idle() && effects.len() == 0
            } else {
                spec_held_indicator(next.spec_pointer(), button) == spec_held_indicator(
                    ctrl.spec_pointer(),
                    button,
                ) + spec_button_balance(spec_effect_pointer_actions(effects), button)
            }
        }),
{
    broadcast use lemma_non_pointer_push, lemma_pointer_push, lemma_sync_config_effects;

    lemma_unfold_controller(ctrl);
    lemma_unfold_spec_step(ctrl, event);
    let (next, effects) = ctrl.spec_step(event);
    lemma_unfold_controller(next);
    assert(spec_effect_pointer_actions(Seq::empty()) =~= Seq::empty());
    match event {
        DriverEvent::PressFailed => {
            lemma_reset_on_disconnect_spec(ctrl.pointer);
        },
        DriverEvent::TouchInput { generation, now_ms, report } => {
            if !ctrl.env.shutting_down {
                if let DeviceState::Active(dev) = ctrl.device {
                    if dev.generation == generation && spec_desired_mode(ctrl)
                        == InputMode::MacTouch && spec_is_converged(ctrl) && ctrl.env.power is Awake
                        && !((report is FocusUnderCursor) && !ctrl.env.access.accessibility) {
                        if let Some(topology) = ctrl.env.topology {
                            let (raw_x, raw_y) = match report {
                                TouchReport::FocusUnderCursor { raw_x, raw_y }
                                | TouchReport::Pointer { raw_x, raw_y, .. } => (raw_x, raw_y),
                            };
                            let point = spec_map_touch_point(topology, raw_x, raw_y);
                            let (_, pair) = ctrl.pointer.spec_step(report, point, now_ms);
                            lemma_step_button_balance_delta(
                                ctrl.pointer,
                                report,
                                point,
                                now_ms,
                                button,
                            );
                            match pair {
                                ActionPair::None => {
                                    assert(spec_effect_pointer_actions(effects) =~= Seq::empty());
                                    assert(spec_action_pair_seq(pair) =~= Seq::empty());
                                },
                                ActionPair::One(act) => {
                                    assert(effects =~= Seq::empty().push(Effect::Pointer(act)));
                                    assert(spec_effect_pointer_actions(effects) =~= seq![act]);
                                    assert(spec_action_pair_seq(pair) =~= seq![act]);
                                },
                                ActionPair::Two(first, second) => {
                                    let s1 = Seq::empty().push(Effect::Pointer(first));
                                    assert(effects =~= s1.push(Effect::Pointer(second)));
                                    assert(spec_effect_pointer_actions(s1) =~= seq![first]);
                                    assert(spec_effect_pointer_actions(effects) =~= seq![
                                        first,
                                        second,
                                    ]);
                                    assert(spec_action_pair_seq(pair) =~= seq![first, second]);
                                },
                            }
                            return;
                        }
                    }
                }
            }
            assert(spec_effect_pointer_actions(effects) =~= Seq::empty());
        },
        _ => {
            lemma_reset_button_balance_delta(ctrl.pointer, button);
            let (_, eff_rel) = spec_push_release(ctrl, Seq::empty());
            let (_, rel) = ctrl.pointer.spec_reset_on_disconnect();
            match rel {
                Some(act) => {
                    assert(eff_rel =~= Seq::empty().push(Effect::Pointer(act)));
                    assert(spec_effect_pointer_actions(eff_rel) =~= seq![act]);
                },
                None => {
                    assert(eff_rel =~= Seq::empty());
                    assert(spec_effect_pointer_actions(eff_rel) =~= Seq::empty());
                },
            }
        },
    }
}

/// Proves two-phase `Mode -> Gesture` ordering, failed outcomes never mutate applied state, retry bounds hold, and unarmed ticks are no-ops.
pub(crate) proof fn lemma_two_phase_config_and_retry_bound(ctrl: Controller, event: DriverEvent)
    requires
        spec_wf(ctrl),
    ensures
        ({
            let (next, effects) = ctrl.spec_step(event);
            spec_wf(next) && (forall|idx: int|
                0 <= idx < effects.len() ==> match #[trigger] effects[idx] {
                    Effect::SendConfig { report: ConfigReport::Gesture(_), .. } => {
                        spec_applied_mode(ctrl) == Some(InputMode::MacTouch) || (
                        matches!(event, DriverEvent::ConfigOutcome { ok: true, .. })
                            && matches!(
																				spec_in_flight(ctrl),
																				Some((ConfigReport::Mode(InputMode::MacTouch), _))
																		))
                    },
                    _ => true,
                }) && match event {
                DriverEvent::ConfigOutcome { ok: false, .. } => {
                    spec_applied_mode(next) == spec_applied_mode(ctrl) && spec_applied_gesture(next)
                        == spec_applied_gesture(ctrl) && (spec_retry_count(ctrl) >= CONFIG_RETRY_MAX
                        && !spec_retry_armed(ctrl) ==> !spec_retry_armed(next) && effects.len()
                        == 0)
                },
                DriverEvent::ConfigOutcome { generation, ok: true, seq } => {
                    (!ctrl.env.shutting_down && spec_active_device(ctrl) == Some(generation))
                        ==> match spec_in_flight(ctrl) {
                        Some((ConfigReport::Mode(mode), in_seq)) => {
                            in_seq == seq ==> (spec_applied_mode(next) == Some(mode)
                                && spec_applied_gesture(next) is None)
                        },
                        _ => true,
                    }
                },
                DriverEvent::ConfigRetryTick => {
                    !spec_retry_armed(ctrl) ==> (next == ctrl && effects.len() == 0)
                },
                _ => true,
            }
        }),
{
    match event {
        DriverEvent::ConfigOutcome { .. }
        | DriverEvent::ConfigRetryTick
        | DriverEvent::ConfigTimerFailed => lemma_two_phase_config_event(ctrl, event),
        DriverEvent::AccessChanged { .. }
        | DriverEvent::DisplayChanged { .. }
        | DriverEvent::SessionChanged { .. } => lemma_two_phase_env_event(ctrl, event),
        DriverEvent::DevicesChanged(_)
        | DriverEvent::SystemDidWake
        | DriverEvent::SystemWillSleep
        | DriverEvent::Shutdown => lemma_two_phase_lifecycle_event(ctrl, event),
        DriverEvent::PressFailed | DriverEvent::TouchInput { .. } => {
            lemma_unfold_controller(ctrl);
            lemma_unfold_spec_step(ctrl, event);
            let (next, _) = ctrl.spec_step(event);
            lemma_unfold_controller(next);
            lemma_reset_on_disconnect_spec(ctrl.pointer);
        },
    }
}

proof fn lemma_two_phase_config_event(ctrl: Controller, event: DriverEvent)
    requires
        spec_wf(ctrl),
        matches!(
						event,
						DriverEvent::ConfigOutcome { .. }
						| DriverEvent::ConfigRetryTick
						| DriverEvent::ConfigTimerFailed
				),
    ensures
        ({
            let (next, effects) = ctrl.spec_step(event);
            spec_wf(next) && (forall|idx: int|
                0 <= idx < effects.len() ==> match #[trigger] effects[idx] {
                    Effect::SendConfig { report: ConfigReport::Gesture(_), .. } => {
                        spec_applied_mode(ctrl) == Some(InputMode::MacTouch) || (
                        matches!(event, DriverEvent::ConfigOutcome { ok: true, .. })
                            && matches!(
																				spec_in_flight(ctrl),
																				Some((ConfigReport::Mode(InputMode::MacTouch), _))
																		))
                    },
                    _ => true,
                }) && match event {
                DriverEvent::ConfigOutcome { ok: false, .. } => {
                    spec_applied_mode(next) == spec_applied_mode(ctrl) && spec_applied_gesture(next)
                        == spec_applied_gesture(ctrl) && (spec_retry_count(ctrl) >= CONFIG_RETRY_MAX
                        && !spec_retry_armed(ctrl) ==> !spec_retry_armed(next) && effects.len()
                        == 0)
                },
                DriverEvent::ConfigOutcome { generation, ok: true, seq } => {
                    (!ctrl.env.shutting_down && spec_active_device(ctrl) == Some(generation))
                        ==> match spec_in_flight(ctrl) {
                        Some((ConfigReport::Mode(mode), in_seq)) => {
                            in_seq == seq ==> (spec_applied_mode(next) == Some(mode)
                                && spec_applied_gesture(next) is None)
                        },
                        _ => true,
                    }
                },
                DriverEvent::ConfigRetryTick => {
                    !spec_retry_armed(ctrl) ==> (next == ctrl && effects.len() == 0)
                },
                _ => true,
            }
        }),
{
    lemma_unfold_controller(ctrl);
    lemma_unfold_spec_step(ctrl, event);
    let (next, _) = ctrl.spec_step(event);
    lemma_unfold_controller(next);
}

proof fn lemma_two_phase_env_event(ctrl: Controller, event: DriverEvent)
    requires
        spec_wf(ctrl),
        matches!(
						event,
						DriverEvent::AccessChanged { .. }
						| DriverEvent::DisplayChanged { .. }
						| DriverEvent::SessionChanged { .. }
				),
    ensures
        ({
            let (next, effects) = ctrl.spec_step(event);
            spec_wf(next) && (forall|idx: int|
                0 <= idx < effects.len() ==> match #[trigger] effects[idx] {
                    Effect::SendConfig { report: ConfigReport::Gesture(_), .. } => {
                        spec_applied_mode(ctrl) == Some(InputMode::MacTouch)
                    },
                    _ => true,
                })
        }),
{
    lemma_unfold_controller(ctrl);
    lemma_unfold_spec_step(ctrl, event);
    let (next, _) = ctrl.spec_step(event);
    lemma_unfold_controller(next);
    lemma_reset_on_disconnect_spec(ctrl.pointer);
}

proof fn lemma_two_phase_lifecycle_event(ctrl: Controller, event: DriverEvent)
    requires
        spec_wf(ctrl),
        matches!(
						event,
						DriverEvent::DevicesChanged(_)
						| DriverEvent::SystemDidWake
						| DriverEvent::SystemWillSleep
						| DriverEvent::Shutdown
				),
    ensures
        ({
            let (next, effects) = ctrl.spec_step(event);
            spec_wf(next) && (forall|idx: int|
                0 <= idx < effects.len() ==> match #[trigger] effects[idx] {
                    Effect::SendConfig { report: ConfigReport::Gesture(_), .. } => {
                        spec_applied_mode(ctrl) == Some(InputMode::MacTouch)
                    },
                    _ => true,
                })
        }),
{
    lemma_unfold_controller(ctrl);
    lemma_unfold_spec_step(ctrl, event);
    let (next, _) = ctrl.spec_step(event);
    lemma_unfold_controller(next);
    lemma_reset_on_disconnect_spec(ctrl.pointer);
}

/// Proves `SystemDidWake` arms the neutral contact gate, non-neutral frames cannot bypass it, and a converged neutral frame unlocks `Awake`.
pub(crate) proof fn lemma_wake_neutral_gate(
    ctrl: Controller,
    generation: DeviceGeneration,
    report: TouchReport,
    now_ms: u64,
)
    ensures
        ({
            let (woke, _) = ctrl.spec_step(DriverEvent::SystemDidWake);
            woke.env.power == PowerState::AwaitingNeutralAfterWake && woke.spec_pointer().is_idle()
        }),
        ctrl.env.power == PowerState::AwaitingNeutralAfterWake && !(
        report matches TouchReport::Pointer { button: None, .. }) ==> ctrl.spec_step(
            DriverEvent::TouchInput { generation, now_ms, report },
        ) == (ctrl, Seq::<Effect>::empty()),
        ctrl.env.power == PowerState::AwaitingNeutralAfterWake && !ctrl.env.shutting_down
            && spec_active_device(ctrl) == Some(generation) && spec_desired_mode(ctrl)
            == InputMode::MacTouch && spec_is_converged(ctrl) && (
        report matches TouchReport::Pointer { button: None, .. }) ==> ({
            let (next, effects) = ctrl.spec_step(
                DriverEvent::TouchInput { generation, now_ms, report },
            );
            next.env.power == PowerState::Awake && effects.len() == 0
        }),
{
    lemma_unfold_controller(ctrl);
    lemma_unfold_spec_step(ctrl, DriverEvent::SystemDidWake);
    let (woke, _) = ctrl.spec_step(DriverEvent::SystemDidWake);
    lemma_unfold_controller(woke);
    lemma_reset_on_disconnect_spec(ctrl.pointer);
    let touch_ev = DriverEvent::TouchInput { generation, now_ms, report };
    lemma_unfold_spec_step(ctrl, touch_ev);
    let (next, _) = ctrl.spec_step(touch_ev);
    lemma_unfold_controller(next);
}

broadcast proof fn lemma_non_pointer_push(effects: Seq<Effect>, eff: Effect)
    requires
        !(eff is Pointer),
    ensures
        #[trigger] spec_effect_pointer_actions(effects.push(eff)) == spec_effect_pointer_actions(
            effects,
        ),
{
    assert(effects.push(eff).drop_last() =~= effects);
    assert(effects.push(eff).last() == eff);
}

broadcast proof fn lemma_pointer_push(effects: Seq<Effect>, act: Action)
    ensures
        #[trigger] spec_effect_pointer_actions(effects.push(Effect::Pointer(act)))
            == spec_effect_pointer_actions(effects).push(act),
{
    assert(effects.push(Effect::Pointer(act)).drop_last() =~= effects);
    assert(effects.push(Effect::Pointer(act)).last() == Effect::Pointer(act));
}

broadcast proof fn lemma_standard_only_push(effects: Seq<Effect>, eff: Effect)
    requires
        spec_effects_standard_only(effects),
        spec_effect_is_standard_only(eff),
    ensures
        #[trigger] spec_effects_standard_only(effects.push(eff)),
{
}

broadcast proof fn lemma_sync_config_effects(ctrl: Controller, prefix: Seq<Effect>)
    ensures
        (#[trigger] spec_sync_config(ctrl, prefix)).0.pointer == ctrl.pointer,
        spec_desired_mode(spec_sync_config(ctrl, prefix).0) == spec_desired_mode(ctrl),
        spec_effect_pointer_actions(spec_sync_config(ctrl, prefix).1)
            == spec_effect_pointer_actions(prefix),
        (spec_desired_mode(ctrl) == InputMode::StandardHid && spec_effects_standard_only(prefix))
            ==> spec_effects_standard_only(spec_sync_config(ctrl, prefix).1),
{
    broadcast use lemma_non_pointer_push, lemma_standard_only_push;

}

/// Returns whether a single effect never activates `MacTouch`, sends `Gesture`, or posts a non-`Release` pointer action.
pub open spec fn spec_effect_is_standard_only(eff: Effect) -> bool {
    match eff {
        Effect::SendConfig { report: ConfigReport::Mode(InputMode::MacTouch), .. }
        | Effect::SendConfig { report: ConfigReport::Gesture(_), .. } => false,
        Effect::Pointer(act) => act is Release,
        _ => true,
    }
}

/// Extracts all [`Effect::Pointer`] actions from an effect sequence in emission order.
pub open spec fn spec_effect_pointer_actions(effects: Seq<Effect>) -> Seq<Action>
    decreases effects.len(),
{
    if effects.len() == 0 {
        Seq::empty()
    } else {
        let prefix = spec_effect_pointer_actions(effects.drop_last());
        match effects.last() {
            Effect::Pointer(act) => prefix.push(act),
            _ => prefix,
        }
    }
}

/// Returns whether every effect in `effects` satisfies [`spec_effect_is_standard_only`].
pub open spec fn spec_effects_standard_only(effects: Seq<Effect>) -> bool {
    forall|idx: int|
        0 <= idx < effects.len() ==> spec_effect_is_standard_only(#[trigger] effects[idx])
}

} // verus!
