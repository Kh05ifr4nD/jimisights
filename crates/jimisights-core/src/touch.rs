//! Verified touch pointer state machine enforcing button pairing and disconnect release.
#[cfg(not(verus_keep_ghost))]
use vstd::prelude::verus;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

use crate::geometry::ScreenPoint;
use crate::protocol::{TouchButton, TouchReport};

verus! {

/// Squared Euclidean pixel distance (`16^2`) required before emitting drag events.
pub const DRAG_THRESHOLD_SQ: u64 = 256;

/// Upper bound on multi-click count emitted for rapid consecutive taps.
pub const MAX_CLICK_COUNT: u8 = 3;

/// Squared Euclidean pixel radius (`14^2`) within which taps increment click count.
pub const MULTI_CLICK_RADIUS_SQ: u64 = 196;

/// Maximum elapsed milliseconds between release and next press for multi-click chaining.
pub const MULTI_CLICK_WINDOW_MS: u64 = 500;

/// Logical mouse button synthesized for `CoreGraphics` events.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MouseButton {
    /// Primary (left) button.
    Left,
    /// Secondary (right) button.
    Right,
}

/// Host-side action produced by stepping [`StateMachine`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PointerAction {
    /// Suppress sub-threshold jitter or no-op transition.
    None,
    /// Bring the window beneath `point` to the front.
    FocusWindow {
        /// Global display coordinate.
        point: ScreenPoint,
    },
    /// Move pointer without any button held.
    MouseMoved {
        /// Global display coordinate.
        point: ScreenPoint,
    },
    /// Press a mouse button.
    ButtonDown {
        /// Button pressed.
        button: MouseButton,
        /// Global display coordinate.
        point: ScreenPoint,
        /// Multi-click count (`1..=3`).
        click_count: u8,
    },
    /// Drag while a mouse button is held.
    ButtonDragged {
        /// Button held.
        button: MouseButton,
        /// Global display coordinate.
        point: ScreenPoint,
        /// Multi-click count (`1..=3`).
        click_count: u8,
    },
    /// Release the currently held mouse button.
    ButtonUp {
        /// Button released.
        button: MouseButton,
        /// Global display coordinate.
        point: ScreenPoint,
        /// Multi-click count (`1..=3`).
        click_count: u8,
    },
}

/// Internal button contact state of [`StateMachine`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PressState {
    /// No button currently pressed.
    Idle,
    /// One button currently pressed.
    Pressed {
        /// Active mouse button.
        button: MouseButton,
        /// Position where the press began.
        down_point: ScreenPoint,
        /// Whether motion has crossed the drag threshold.
        dragging: bool,
    },
}

/// Verified state machine translating decoded touch reports into paired mouse events.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StateMachine {
    press: PressState,
    click_count: u8,
    last_down_point: ScreenPoint,
    last_up_ms: u64,
    has_last_up: bool,
    last_point: ScreenPoint,
}

impl StateMachine {
    const fn begin_press(
        &mut self,
        button: MouseButton,
        point: ScreenPoint,
        now_ms: u64,
    ) -> (action: PointerAction)
        requires
            old(self).well_formed(),
            old(self).spec_press() is Idle,
            point.is_bounded(),
        ensures
            final(self).well_formed(),
            final(self).spec_press() == (PressState::Pressed {
                button,
                down_point: point,
                dragging: false,
            }),
            match action {
                PointerAction::ButtonDown { button: out_btn, point: out_pt, click_count } => {
                    out_btn == button && out_pt == point && 1 <= click_count <= MAX_CLICK_COUNT
                },
                _ => false,
            },
    {
        let within_window = self.has_last_up && now_ms >= self.last_up_ms && {
            #[expect(clippy::arithmetic_side_effects, reason = "Verus verifies now_ms >= last_up_ms")]
            let elapsed = now_ms - self.last_up_ms;
            elapsed <= MULTI_CLICK_WINDOW_MS
        };
        let within_radius = distance_sq(point, self.last_down_point) <= MULTI_CLICK_RADIUS_SQ;
        let next_count = if within_window && within_radius && self.click_count >= 1_u8
            && self.click_count < MAX_CLICK_COUNT {
            #[expect(clippy::arithmetic_side_effects, reason = "Verus verifies click_count < MAX_CLICK_COUNT")]
            let incremented = self.click_count + 1_u8;
            incremented
        } else {
            1_u8
        };
        self.click_count = next_count;
        self.last_down_point = point;
        self.press = PressState::Pressed { button, down_point: point, dragging: false };
        PointerAction::ButtonDown { button, point, click_count: next_count }
    }

    /// Returns whether no mouse button is currently held.
    pub open spec fn is_idle(self) -> bool {
        self.spec_press() is Idle
    }

    /// Returns whether stepping `report` will inspect `now_ms` (press/release edges only).
    #[must_use]
    pub const fn needs_timestamp(&self, report: TouchReport) -> (needed: bool)
        ensures
            needed == match report {
                TouchReport::FocusUnderCursor { .. } => false,
                TouchReport::Pointer { button, .. } => {
                    match (self.spec_press(), button) {
                        (PressState::Idle, TouchButton::Primary | TouchButton::Secondary)
                        | (PressState::Pressed { .. }, TouchButton::Released) => true,
                        _ => false,
                    }
                },
            },
    {
        match report {
            TouchReport::FocusUnderCursor { .. } => false,
            TouchReport::Pointer { button, .. } => {
                matches!(
                    (self.press, button),
                    (PressState::Idle, TouchButton::Primary | TouchButton::Secondary) | (
                        PressState::Pressed { .. },
                        TouchButton::Released,
                    )
                )
            },
        }
    }

    /// Creates a fresh state machine in the `Idle` state.
    #[must_use]
    pub const fn new() -> (machine: Self)
        ensures
            machine.well_formed(),
            machine.is_idle(),
    {
        let origin = ScreenPoint { horiz: 0_i32, vert: 0_i32 };
        Self {
            press: PressState::Idle,
            click_count: 0_u8,
            last_down_point: origin,
            last_up_ms: 0_u64,
            has_last_up: false,
            last_point: origin,
        }
    }

    /// Returns the current press state.
    #[must_use]
    pub const fn press_state(&self) -> (state: PressState)
        ensures
            state == self.spec_press(),
    {
        self.press
    }

    /// Releases any held button on device disconnect or system sleep.
    pub const fn reset_on_disconnect(&mut self) -> (action: PointerAction)
        requires
            old(self).well_formed(),
        ensures
            final(self).well_formed(),
            final(self).spec_press() is Idle,
            match old(self).spec_press() {
                PressState::Idle => action is None,
                PressState::Pressed { button, .. } => {
                    match action {
                        PointerAction::ButtonUp { button: up_btn, click_count, .. } => {
                            up_btn == button && 1 <= click_count <= MAX_CLICK_COUNT
                        },
                        _ => false,
                    }
                },
            },
    {
        match self.press {
            PressState::Idle => PointerAction::None,
            PressState::Pressed { button, .. } => {
                let point = self.last_point;
                let count = self.click_count;
                self.press = PressState::Idle;
                self.has_last_up = false;
                self.click_count = 0_u8;
                PointerAction::ButtonUp { button, point, click_count: count }
            },
        }
    }

    /// Specification accessor for the internal press state.
    pub closed spec fn spec_press(self) -> PressState {
        self.press
    }

    /// Advances the state machine by one decoded touch report at `point` and timestamp `now_ms`.
    pub const fn step(&mut self, report: TouchReport, point: ScreenPoint, now_ms: u64) -> (action:
        PointerAction)
        requires
            old(self).well_formed(),
            point.is_bounded(),
        ensures
            final(self).well_formed(),
            match report {
                TouchReport::FocusUnderCursor { .. } => {
                    action == (PointerAction::FocusWindow { point }) && final(self).spec_press()
                        == old(self).spec_press()
                },
                TouchReport::Pointer { button, .. } => {
                    match (old(self).spec_press(), button) {
                        (PressState::Idle, TouchButton::Released) => {
                            action == (PointerAction::MouseMoved { point })
                                && final(self).spec_press() is Idle
                        },
                        (PressState::Idle, TouchButton::Primary) => {
                            match action {
                                PointerAction::ButtonDown {
                                    button: out_btn,
                                    point: out_pt,
                                    click_count,
                                } => out_btn == MouseButton::Left && out_pt == point && 1
                                    <= click_count <= MAX_CLICK_COUNT && final(self).spec_press()
                                    == (PressState::Pressed {
                                    button: MouseButton::Left,
                                    down_point: point,
                                    dragging: false,
                                }),
                                _ => false,
                            }
                        },
                        (PressState::Idle, TouchButton::Secondary) => {
                            match action {
                                PointerAction::ButtonDown {
                                    button: out_btn,
                                    point: out_pt,
                                    click_count,
                                } => out_btn == MouseButton::Right && out_pt == point && 1
                                    <= click_count <= MAX_CLICK_COUNT && final(self).spec_press()
                                    == (PressState::Pressed {
                                    button: MouseButton::Right,
                                    down_point: point,
                                    dragging: false,
                                }),
                                _ => false,
                            }
                        },
                        (PressState::Pressed { button: held, .. }, TouchButton::Released) => {
                            match action {
                                PointerAction::ButtonUp {
                                    button: out_btn,
                                    point: out_pt,
                                    click_count,
                                } => out_btn == held && out_pt == point && 1 <= click_count
                                    <= MAX_CLICK_COUNT && final(self).spec_press() is Idle,
                                _ => false,
                            }
                        },
                        (PressState::Pressed { button: held, .. }, TouchButton::Primary)
                        | (PressState::Pressed { button: held, .. }, TouchButton::Secondary) => {
                            match final(self).spec_press() {
                                PressState::Pressed { button: next_btn, .. } => next_btn == held
                                    && match action {
                                    PointerAction::None => true,
                                    PointerAction::ButtonDragged {
                                        button: out_btn,
                                        point: out_pt,
                                        click_count,
                                    } => out_btn == held && out_pt == point && 1 <= click_count
                                        <= MAX_CLICK_COUNT,
                                    _ => false,
                                },
                                PressState::Idle => false,
                            }
                        },
                    }
                },
            },
    {
        self.last_point = point;
        match report {
            TouchReport::FocusUnderCursor { .. } => PointerAction::FocusWindow { point },
            TouchReport::Pointer { button, .. } => {
                match (self.press, button) {
                    (PressState::Idle, TouchButton::Released) => PointerAction::MouseMoved {
                        point,
                    },
                    (PressState::Idle, TouchButton::Primary) => self.begin_press(
                        MouseButton::Left,
                        point,
                        now_ms,
                    ),
                    (PressState::Idle, TouchButton::Secondary) => self.begin_press(
                        MouseButton::Right,
                        point,
                        now_ms,
                    ),
                    (PressState::Pressed { button: held, .. }, TouchButton::Released) => {
                        let count = self.click_count;
                        self.press = PressState::Idle;
                        self.last_up_ms = now_ms;
                        self.has_last_up = true;
                        PointerAction::ButtonUp { button: held, point, click_count: count }
                    },
                    (
                        PressState::Pressed { button: held, down_point, dragging },
                        TouchButton::Primary
                        | TouchButton::Secondary,
                    ) => self.update_drag(held, down_point, dragging, point),
                }
            },
        }
    }

    const fn update_drag(
        &mut self,
        held: MouseButton,
        down_point: ScreenPoint,
        dragging: bool,
        point: ScreenPoint,
    ) -> (action: PointerAction)
        requires
            old(self).well_formed(),
            old(self).spec_press() == (PressState::Pressed { button: held, down_point, dragging }),
            point.is_bounded(),
        ensures
            final(self).well_formed(),
            match final(self).spec_press() {
                PressState::Pressed { button: next_btn, .. } => next_btn == held && match action {
                    PointerAction::None => true,
                    PointerAction::ButtonDragged {
                        button: out_btn,
                        point: out_pt,
                        click_count,
                    } => { out_btn == held && out_pt == point && 1 <= click_count <= MAX_CLICK_COUNT
                    },
                    _ => false,
                },
                PressState::Idle => false,
            },
    {
        let moved_far = distance_sq(point, down_point) >= DRAG_THRESHOLD_SQ;
        if dragging || moved_far {
            self.press = PressState::Pressed { button: held, down_point, dragging: true };
            PointerAction::ButtonDragged { button: held, point, click_count: self.click_count }
        } else {
            PointerAction::None
        }
    }

    /// Core structural invariant maintained across all state transitions.
    pub closed spec fn well_formed(self) -> bool {
        self.click_count <= MAX_CLICK_COUNT && self.last_down_point.is_bounded()
            && self.last_point.is_bounded() && match self.press {
            PressState::Idle => true,
            PressState::Pressed { down_point, .. } => {
                1 <= self.click_count <= MAX_CLICK_COUNT && down_point.is_bounded()
            },
        }
    }
}

impl Default for StateMachine {
    fn default() -> Self {
        Self::new()
    }
}

/// Computes squared Euclidean distance between two bounded screen points without overflow.
#[expect(
    clippy::arithmetic_side_effects,
    clippy::cast_sign_loss,
    reason = "Verus verifies bounded difference and non-negative product fit cleanly in u64"
)]
#[must_use]
pub const fn distance_sq(lhs: ScreenPoint, rhs: ScreenPoint) -> (dist_sq: u64)
    requires
        lhs.is_bounded(),
        rhs.is_bounded(),
    ensures
        dist_sq as int == (lhs.horiz as int - rhs.horiz as int) * (lhs.horiz as int
            - rhs.horiz as int) + (lhs.vert as int - rhs.vert as int) * (lhs.vert as int
            - rhs.vert as int),
{
    let delta_horiz: i64 = (lhs.horiz as i64) - (rhs.horiz as i64);
    let delta_vert: i64 = (lhs.vert as i64) - (rhs.vert as i64);
    proof {
        assert(0 <= delta_horiz * delta_horiz <= 81_920 * 81_920) by (nonlinear_arith)
            requires
                -81_920 <= delta_horiz <= 81_920,
        ;
        assert(0 <= delta_vert * delta_vert <= 81_920 * 81_920) by (nonlinear_arith)
            requires
                -81_920 <= delta_vert <= 81_920,
        ;
    }
    let horiz_sq: u64 = (delta_horiz * delta_horiz) as u64;
    let vert_sq: u64 = (delta_vert * delta_vert) as u64;
    horiz_sq + vert_sq
}

} // verus!
