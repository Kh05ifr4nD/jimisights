//! Verus trajectory, clock-rollback, and per-action prefix balance proofs for [`super::StateMachine`].
use vstd::prelude::*;

use super::{
	Action, ActionPair, PressState, StateMachine, lemma_reset_on_disconnect_spec,
	lemma_step_single_button_post, lemma_step_two_releases_held, spec_qualifies_as_click,
};
use crate::geometry::DisplayPoint;
use crate::protocol::{Button, TouchReport};

verus! {

/// Ghost input event for trajectory-level verification of [`StateMachine`].
pub enum TraceInput {
    /// Step the pointer state machine with a decoded touch report.
    Step { report: TouchReport, point: DisplayPoint, now_ms: u64 },
    /// Reset the pointer state machine on disconnect, sleep, or focus-loss path.
    Reset,
}

/// Proves button balance distributes additively across concatenated action sequences.
pub proof fn lemma_button_balance_concat(lhs: Seq<Action>, rhs: Seq<Action>, button: Button)
    ensures
        spec_button_balance(lhs + rhs, button) == spec_button_balance(lhs, button)
            + spec_button_balance(rhs, button),
    decreases rhs.len(),
{
    if rhs.len() == 0 {
        assert(lhs + rhs =~= lhs);
    } else {
        let rhs_prefix = rhs.drop_last();
        assert((lhs + rhs).drop_last() =~= lhs + rhs_prefix);
        assert((lhs + rhs).last() == rhs.last());
        lemma_button_balance_concat(lhs, rhs_prefix, button);
    }
}

/// Proves clock rollback (`release_ms < down_ms`) disqualifies a tap from multi-click chaining.
pub proof fn lemma_clock_rollback_rejected(
    state: StateMachine,
    held: Button,
    down_point: DisplayPoint,
    down_ms: u64,
    dragging: bool,
    point: DisplayPoint,
    release_ms: u64,
    press_ms: u64,
)
    requires
        release_ms < down_ms,
        state.spec_press_state() == (PressState::Pressed {
            button: held,
            down_point,
            down_ms,
            dragging,
        }),
    ensures
        !spec_qualifies_as_click(down_point, down_ms, dragging, point, release_ms),
        ({
            let (after_rel, _) = state.spec_step(
                TouchReport::Pointer { button: None, raw_x: 0_u16, raw_y: 0_u16 },
                point,
                release_ms,
            );
            let (_, pair) = after_rel.spec_step(
                TouchReport::Pointer { button: Some(held), raw_x: 0_u16, raw_y: 0_u16 },
                point,
                press_ms,
            );
            !after_rel.spec_has_last_click() && match pair {
                ActionPair::One(Action::Press { click_count, .. }) => click_count@ == 1,
                _ => false,
            }
        }),
{
    broadcast use vstd::std_specs::nonzero::group_nonzero_axioms;

}

/// Proves [`StateMachine::spec_reset_on_disconnect`] preserves exact button balance accounting.
pub proof fn lemma_reset_button_balance_delta(state: StateMachine, button: Button)
    ensures
        ({
            let (next, action) = state.spec_reset_on_disconnect();
            let emitted = match action {
                None => Seq::empty(),
                Some(act) => seq![act],
            };
            spec_held_indicator(next, button) == spec_held_indicator(state, button)
                + spec_button_balance(emitted, button)
        }),
{
    lemma_reset_on_disconnect_spec(state);
    let (_, action) = state.spec_reset_on_disconnect();
    if let Some(act) = action {
        lemma_button_balance_small(act, act, button);
    }
}

/// Proves a single [`StateMachine::spec_step`] preserves exact button balance accounting.
pub proof fn lemma_step_button_balance_delta(
    state: StateMachine,
    report: TouchReport,
    point: DisplayPoint,
    now_ms: u64,
    button: Button,
)
    ensures
        ({
            let (next, pair) = state.spec_step(report, point, now_ms);
            spec_held_indicator(next, button) == spec_held_indicator(state, button)
                + spec_button_balance(spec_action_pair_seq(pair), button)
        }),
{
    let (_, pair) = state.spec_step(report, point, now_ms);
    match pair {
        ActionPair::None => {
            lemma_step_two_releases_held(state, report, point, now_ms);
        },
        ActionPair::One(act) => {
            lemma_step_two_releases_held(state, report, point, now_ms);
            lemma_step_single_button_post(state, report, point, now_ms);
            lemma_button_balance_small(act, act, button);
        },
        ActionPair::Two(first, second) => {
            lemma_step_two_releases_held(state, report, point, now_ms);
            lemma_button_balance_small(first, second, button);
        },
    }
}

/// Proves a disconnect reset preserves button balance and mutual exclusion across every action prefix.
pub proof fn lemma_reset_action_prefixes(state: StateMachine)
    ensures
        ({
            let (_, action) = state.spec_reset_on_disconnect();
            let step_seq = spec_reset_action_seq(action);
            let base_pri = spec_held_indicator(state, Button::Primary);
            let base_sec = spec_held_indicator(state, Button::Secondary);
            forall|idx: int|
                0 <= idx <= step_seq.len() ==> {
                    let pref = #[trigger] step_seq.take(idx);
                    let bal_pri = base_pri + spec_button_balance(pref, Button::Primary);
                    let bal_sec = base_sec + spec_button_balance(pref, Button::Secondary);
                    0 <= bal_pri <= 1 && 0 <= bal_sec <= 1 && bal_pri + bal_sec <= 1
                }
        }),
{
    lemma_reset_on_disconnect_spec(state);
    lemma_reset_button_balance_delta(state, Button::Primary);
    lemma_reset_button_balance_delta(state, Button::Secondary);
    let (_, action) = state.spec_reset_on_disconnect();
    let step_seq = spec_reset_action_seq(action);
    assert forall|idx: int| 0 <= idx <= step_seq.len() implies {
        let pref = #[trigger] step_seq.take(idx);
        let bal_pri = spec_held_indicator(state, Button::Primary) + spec_button_balance(
            pref,
            Button::Primary,
        );
        let bal_sec = spec_held_indicator(state, Button::Secondary) + spec_button_balance(
            pref,
            Button::Secondary,
        );
        0 <= bal_pri <= 1 && 0 <= bal_sec <= 1 && bal_pri + bal_sec <= 1
    } by {
        if idx == 0 {
            assert(step_seq.take(idx) =~= Seq::empty());
        } else {
            assert(step_seq.take(idx) =~= step_seq);
        }
    };
}

/// Proves splitting a prefix of a concatenated sequence into prefix pieces.
pub proof fn lemma_seq_concat_take<T>(lhs: Seq<T>, rhs: Seq<T>, k: int)
    requires
        0 <= k <= (lhs + rhs).len(),
    ensures
        k <= lhs.len() ==> (lhs + rhs).take(k) =~= lhs.take(k),
        k > lhs.len() ==> (lhs + rhs).take(k) =~= lhs + rhs.take(k - lhs.len()),
{
}

/// Proves a single [`StateMachine::spec_step`] preserves button bounds and mutual exclusion at every individual action prefix, including between `ActionPair::Two(release, press)`.
pub proof fn lemma_step_action_pair_prefixes(
    state: StateMachine,
    report: TouchReport,
    point: DisplayPoint,
    now_ms: u64,
)
    ensures
        ({
            let (_, pair) = state.spec_step(report, point, now_ms);
            let step_seq = spec_action_pair_seq(pair);
            let base_pri = spec_held_indicator(state, Button::Primary);
            let base_sec = spec_held_indicator(state, Button::Secondary);
            forall|idx: int|
                0 <= idx <= step_seq.len() ==> {
                    let pref = #[trigger] step_seq.take(idx);
                    let bal_pri = base_pri + spec_button_balance(pref, Button::Primary);
                    let bal_sec = base_sec + spec_button_balance(pref, Button::Secondary);
                    0 <= bal_pri <= 1 && 0 <= bal_sec <= 1 && bal_pri + bal_sec <= 1
                }
        }),
{
    lemma_step_button_balance_delta(state, report, point, now_ms, Button::Primary);
    lemma_step_button_balance_delta(state, report, point, now_ms, Button::Secondary);
    let (_, pair) = state.spec_step(report, point, now_ms);
    let step_seq = spec_action_pair_seq(pair);
    assert forall|idx: int| 0 <= idx <= step_seq.len() implies {
        let pref = #[trigger] step_seq.take(idx);
        let bal_pri = spec_held_indicator(state, Button::Primary) + spec_button_balance(
            pref,
            Button::Primary,
        );
        let bal_sec = spec_held_indicator(state, Button::Secondary) + spec_button_balance(
            pref,
            Button::Secondary,
        );
        0 <= bal_pri <= 1 && 0 <= bal_sec <= 1 && bal_pri + bal_sec <= 1
    } by {
        if idx == 0 {
            assert(step_seq.take(idx) =~= Seq::empty());
        } else if idx == step_seq.len() {
            assert(step_seq.take(idx) =~= step_seq);
        } else {
            match pair {
                ActionPair::Two(first, second) => {
                    assert(idx == 1);
                    assert(step_seq.take(1) =~= seq![first]);
                    lemma_step_two_releases_held(state, report, point, now_ms);
                    lemma_button_balance_small(first, second, Button::Primary);
                    lemma_button_balance_small(first, second, Button::Secondary);
                },
                ActionPair::None | ActionPair::One(_) => {
                    assert(false);
                },
            }
        }
    };
}

/// Proves arbitrary trajectories preserve button pairing, mutual exclusion across every individual action prefix, and reset idleness.
pub proof fn lemma_trace_button_balance(inputs: Seq<TraceInput>)
    ensures
        ({
            let (final_state, actions) = spec_step_trace(inputs);
            let bal_pri = spec_button_balance(actions, Button::Primary);
            let bal_sec = spec_button_balance(actions, Button::Secondary);
            0 <= bal_pri <= 1 && 0 <= bal_sec <= 1 && bal_pri + bal_sec <= 1 && (bal_pri == 1 <==> (
            final_state.spec_held_button() == Some(Button::Primary))) && (bal_sec == 1 <==> (
            final_state.spec_held_button() == Some(Button::Secondary))) && (inputs.len() > 0
                && inputs.last() is Reset ==> final_state.is_idle() && bal_pri == 0 && bal_sec == 0)
                && (forall|k: int|
                0 <= k <= actions.len() ==> {
                    let pref = #[trigger] actions.take(k);
                    let pref_pri = spec_button_balance(pref, Button::Primary);
                    let pref_sec = spec_button_balance(pref, Button::Secondary);
                    0 <= pref_pri <= 1 && 0 <= pref_sec <= 1 && pref_pri + pref_sec <= 1
                })
        }),
    decreases inputs.len(),
{
    if inputs.len() == 0 {
        let (_, actions) = spec_step_trace(inputs);
        assert forall|k: int| 0 <= k <= actions.len() implies {
            let pref = #[trigger] actions.take(k);
            let pref_pri = spec_button_balance(pref, Button::Primary);
            let pref_sec = spec_button_balance(pref, Button::Secondary);
            0 <= pref_pri <= 1 && 0 <= pref_sec <= 1 && pref_pri + pref_sec <= 1
        } by {
            assert(actions.take(k) =~= Seq::empty());
        };
        return;
    }
    let prefix = inputs.drop_last();
    lemma_trace_button_balance(prefix);
    let (prev_state, prev_actions) = spec_step_trace(prefix);
    let (_, actions) = spec_step_trace(inputs);
    assert(spec_button_balance(prev_actions, Button::Primary) == spec_held_indicator(
        prev_state,
        Button::Primary,
    ));
    assert(spec_button_balance(prev_actions, Button::Secondary) == spec_held_indicator(
        prev_state,
        Button::Secondary,
    ));
    let step_seq = match inputs.last() {
        TraceInput::Step { report, point, now_ms } => {
            let (_, pair) = prev_state.spec_step(report, point, now_ms);
            lemma_step_button_balance_delta(prev_state, report, point, now_ms, Button::Primary);
            lemma_step_button_balance_delta(prev_state, report, point, now_ms, Button::Secondary);
            lemma_step_action_pair_prefixes(prev_state, report, point, now_ms);
            spec_action_pair_seq(pair)
        },
        TraceInput::Reset => {
            let (_, action) = prev_state.spec_reset_on_disconnect();
            lemma_reset_button_balance_delta(prev_state, Button::Primary);
            lemma_reset_button_balance_delta(prev_state, Button::Secondary);
            lemma_reset_action_prefixes(prev_state);
            match action {
                None => Seq::empty(),
                Some(act) => seq![act],
            }
        },
    };
    assert(actions =~= prev_actions + step_seq);
    lemma_button_balance_concat(prev_actions, step_seq, Button::Primary);
    lemma_button_balance_concat(prev_actions, step_seq, Button::Secondary);
    assert forall|k: int| 0 <= k <= actions.len() implies {
        let pref = #[trigger] actions.take(k);
        let pref_pri = spec_button_balance(pref, Button::Primary);
        let pref_sec = spec_button_balance(pref, Button::Secondary);
        0 <= pref_pri <= 1 && 0 <= pref_sec <= 1 && pref_pri + pref_sec <= 1
    } by {
        lemma_seq_concat_take(prev_actions, step_seq, k);
        if k <= prev_actions.len() {
            assert(actions.take(k) =~= prev_actions.take(k));
        } else {
            let rem = k - prev_actions.len();
            let sub = step_seq.take(rem);
            assert(0 <= rem <= step_seq.len());
            assert(actions.take(k) =~= prev_actions + sub);
            lemma_button_balance_concat(prev_actions, sub, Button::Primary);
            lemma_button_balance_concat(prev_actions, sub, Button::Secondary);
            match inputs.last() {
                TraceInput::Step { report, point, now_ms } => {
                    lemma_step_action_pair_prefixes(prev_state, report, point, now_ms);
                    let (_, pair) = prev_state.spec_step(report, point, now_ms);
                    assert(spec_action_pair_seq(pair).take(rem) == sub);
                    assert(0 <= spec_held_indicator(prev_state, Button::Primary)
                        + spec_button_balance(sub, Button::Primary) <= 1);
                    assert(0 <= spec_held_indicator(prev_state, Button::Secondary)
                        + spec_button_balance(sub, Button::Secondary) <= 1);
                    assert(spec_held_indicator(prev_state, Button::Primary) + spec_button_balance(
                        sub,
                        Button::Primary,
                    ) + spec_held_indicator(prev_state, Button::Secondary) + spec_button_balance(
                        sub,
                        Button::Secondary,
                    ) <= 1);
                },
                TraceInput::Reset => {
                    lemma_reset_action_prefixes(prev_state);
                    let (_, action) = prev_state.spec_reset_on_disconnect();
                    assert(spec_reset_action_seq(action).take(rem) == sub);
                },
            }
        }
    };
}

/// Converts an optional reset action into a `Seq<Action>`.
pub open spec fn spec_reset_action_seq(action: Option<Action>) -> Seq<Action> {
    match action {
        None => Seq::empty(),
        Some(act) => seq![act],
    }
}

pub(super) proof fn lemma_button_balance_small(first: Action, second: Action, button: Button)
    ensures
        spec_button_balance(Seq::empty(), button) == 0,
        spec_button_balance(seq![first], button) == spec_action_button_delta(first, button),
        spec_button_balance(seq![first, second], button) == spec_action_button_delta(first, button)
            + spec_action_button_delta(second, button),
{
    let one = seq![first];
    assert(one.len() == 1);
    assert(one.drop_last() =~= Seq::empty());
    assert(one.last() == first);
    assert(spec_button_balance(one, button) == spec_button_balance(Seq::empty(), button)
        + spec_action_button_delta(first, button));
    let two = seq![first, second];
    assert(two.len() == 2);
    assert(two.drop_last() =~= one);
    assert(two.last() == second);
    assert(spec_button_balance(two, button) == spec_button_balance(one, button)
        + spec_action_button_delta(second, button));
}

/// Evaluates a sequence of [`TraceInput`] transitions starting from [`StateMachine::spec_new`].
pub open spec fn spec_step_trace(inputs: Seq<TraceInput>) -> (StateMachine, Seq<Action>)
    decreases inputs.len(),
{
    if inputs.len() == 0 {
        (StateMachine::spec_new(), Seq::empty())
    } else {
        let (prev_state, prev_actions) = spec_step_trace(inputs.drop_last());
        match inputs.last() {
            TraceInput::Step { report, point, now_ms } => {
                let (next_state, pair) = prev_state.spec_step(report, point, now_ms);
                (next_state, prev_actions + spec_action_pair_seq(pair))
            },
            TraceInput::Reset => {
                let (next_state, action) = prev_state.spec_reset_on_disconnect();
                let step_seq = match action {
                    None => Seq::empty(),
                    Some(act) => seq![act],
                };
                (next_state, prev_actions + step_seq)
            },
        }
    }
}

/// Returns the signed held-button delta (`+1` press, `-1` release, `0` otherwise) for `action` on `button`.
pub open spec fn spec_action_button_delta(action: Action, button: Button) -> int {
    match action {
        Action::Press { button: btn, .. } => if btn == button {
            1
        } else {
            0
        },
        Action::Release { button: btn, .. } => if btn == button {
            -1
        } else {
            0
        },
        Action::FocusWindow { .. } | Action::Move { .. } | Action::Drag { .. } => 0,
    }
}

/// Converts an [`ActionPair`] into an ordered `Seq<Action>`.
pub open spec fn spec_action_pair_seq(pair: ActionPair) -> Seq<Action> {
    match pair {
        ActionPair::None => Seq::empty(),
        ActionPair::One(act) => seq![act],
        ActionPair::Two(first, second) => seq![first, second],
    }
}

/// Computes the net press-minus-release balance for `button` over `actions`.
pub open spec fn spec_button_balance(actions: Seq<Action>, button: Button) -> int
    decreases actions.len(),
{
    if actions.len() == 0 {
        0
    } else {
        spec_button_balance(actions.drop_last(), button) + spec_action_button_delta(
            actions.last(),
            button,
        )
    }
}

/// Returns `1` when `state` currently holds `button`, otherwise `0`.
pub open spec fn spec_held_indicator(state: StateMachine, button: Button) -> int {
    if state.spec_held_button() == Some(button) {
        1
    } else {
        0
    }
}

} // verus!
