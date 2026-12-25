//! Verified USB HID report codecs for the touchscreen controller.
#[cfg(not(verus_keep_ghost))]
use vstd::prelude::verus;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

verus! {

/// Valid bitmask for byte 2 of gesture feature report `0x1C`.
pub const GESTURE_FLAGS_VALID_MASK: u8 = 0x5F;

/// Bitmask enabling auto-focus on scroll gestures in report `0x1C`.
pub const GESTURE_FLAG_SCROLL_AUTO_FOCUS: u8 = 0x08;

/// Bitmask enabling inverted scroll direction in report `0x1C`.
pub const GESTURE_FLAG_SCROLL_INVERT: u8 = 0x40;

/// Bitmask enabling single-finger scroll mode in report `0x1C`.
pub const GESTURE_FLAG_SINGLE_FINGER_SCROLL: u8 = 0x04;

/// Bitmask enabling stylus right-click in report `0x1C`.
pub const GESTURE_FLAG_STYLUS_RIGHT_CLICK: u8 = 0x01;

/// Bitmask enabling stylus scrolling in report `0x1C`.
pub const GESTURE_FLAG_STYLUS_SCROLL: u8 = 0x02;

/// Bitmask enabling auto-focus on zoom gestures in report `0x1C`.
pub const GESTURE_FLAG_ZOOM_AUTO_FOCUS: u8 = 0x10;

/// Feature report payload length byte (`62`) for gesture parameter packets.
pub const GESTURE_PAYLOAD_LEN: u8 = 0x3E;

/// Feature report identifier (`0x1C`) for gesture parameter packets.
pub const GESTURE_REPORT_ID: u8 = 0x1C;

/// Total byte length of a gesture parameter feature report.
pub const GESTURE_REPORT_LEN: usize = 64;

/// HID digitizer primary usage page.
pub const HID_DIGITIZER_USAGE_PAGE: u16 = 0x000D;

/// USB product identifier for the `WingCool` touch controller.
pub const HID_PRODUCT_ID: u16 = 0x0529;

/// USB vendor identifier for the `WingCool` touch controller.
pub const HID_VENDOR_ID: u16 = 0x27C6;

/// Feature report identifier (`0x21`) for input mode switching.
pub const MODE_REPORT_ID: u8 = 0x21;

/// Total byte length of an input mode feature report.
pub const MODE_REPORT_LEN: usize = 3;

/// Maximum raw X coordinate reported by the controller.
pub const RAW_X_MAX: u16 = 16_384;

/// Maximum raw Y coordinate reported by the controller.
pub const RAW_Y_MAX: u16 = 9_600;

/// Low-nibble bitmask extracting pointer button state from touch report `0x17`.
pub const TOUCH_FLAG_BUTTON_MASK: u8 = 0x0F;

/// Flag byte indicating a focus-under-cursor request in touch report `0x17`.
pub const TOUCH_FLAG_FOCUS_WINDOW: u8 = 0x10;

/// Input report identifier (`0x17`) for touch pointer frames.
pub const TOUCH_REPORT_ID: u8 = 0x17;

/// Minimum byte length of a touch pointer input report.
pub const TOUCH_REPORT_LEN: usize = 6;

/// Active pointer button carried in report `0x17` and pointer state transitions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Button {
    /// Primary (left) button.
    Primary,
    /// Secondary (right) button.
    Secondary,
}

/// Bitflags carried in byte 2 of gesture feature report `0x1C`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GestureFlags(u8);

impl GestureFlags {
    /// Returns the default gesture flags (two-finger scroll, natural direction, scroll/zoom auto-focus, and stylus right-click/scroll enabled).
    #[must_use]
    pub const fn const_default() -> (flags: Self)
        ensures
            flags.spec_wire_byte() == (GESTURE_FLAG_STYLUS_RIGHT_CLICK | GESTURE_FLAG_STYLUS_SCROLL
                | GESTURE_FLAG_SCROLL_AUTO_FOCUS | GESTURE_FLAG_ZOOM_AUTO_FOCUS),
    {
        let raw = GESTURE_FLAG_STYLUS_RIGHT_CLICK | GESTURE_FLAG_STYLUS_SCROLL
            | GESTURE_FLAG_SCROLL_AUTO_FOCUS | GESTURE_FLAG_ZOOM_AUTO_FOCUS;
        proof {
            assert((raw & !GESTURE_FLAGS_VALID_MASK) == 0) by (bit_vector)
                requires
                    raw == (GESTURE_FLAG_STYLUS_RIGHT_CLICK | GESTURE_FLAG_STYLUS_SCROLL
                        | GESTURE_FLAG_SCROLL_AUTO_FOCUS | GESTURE_FLAG_ZOOM_AUTO_FOCUS),
            ;
        }
        Self(raw)
    }

    /// Parses a wire byte into validated gesture flags, rejecting unknown reserved bits.
    #[must_use]
    pub const fn from_wire_byte(raw: u8) -> (parsed: Option<Self>)
        ensures
            match parsed {
                Some(flags) => flags.spec_wire_byte() == raw && (raw & !GESTURE_FLAGS_VALID_MASK)
                    == 0,
                None => (raw & !GESTURE_FLAGS_VALID_MASK) != 0,
            },
    {
        if (raw & !GESTURE_FLAGS_VALID_MASK) == 0_u8 {
            Some(Self(raw))
        } else {
            None
        }
    }

    /// Returns whether auto-focus on scroll gestures is enabled.
    #[must_use]
    pub const fn scroll_auto_focus(self) -> (enabled: bool)
        ensures
            enabled == ((self.spec_wire_byte() & GESTURE_FLAG_SCROLL_AUTO_FOCUS) != 0),
    {
        (self.0 & GESTURE_FLAG_SCROLL_AUTO_FOCUS) != 0_u8
    }

    /// Returns whether scroll direction inversion is enabled.
    #[must_use]
    pub const fn scroll_invert(self) -> (enabled: bool)
        ensures
            enabled == ((self.spec_wire_byte() & GESTURE_FLAG_SCROLL_INVERT) != 0),
    {
        (self.0 & GESTURE_FLAG_SCROLL_INVERT) != 0_u8
    }

    /// Returns whether single-finger scroll mode is enabled.
    #[must_use]
    pub const fn single_finger_scroll(self) -> (enabled: bool)
        ensures
            enabled == ((self.spec_wire_byte() & GESTURE_FLAG_SINGLE_FINGER_SCROLL) != 0),
    {
        (self.0 & GESTURE_FLAG_SINGLE_FINGER_SCROLL) != 0_u8
    }

    /// Specification accessor for the underlying wire byte.
    pub closed spec fn spec_wire_byte(self) -> u8 {
        self.0
    }

    #[verifier::type_invariant]
    closed spec fn wf(self) -> bool {
        (self.0 & !GESTURE_FLAGS_VALID_MASK) == 0
    }

    /// Returns the raw wire byte representation.
    #[must_use]
    pub const fn wire_byte(self) -> (byte: u8)
        ensures
            byte == self.spec_wire_byte(),
            (byte & !GESTURE_FLAGS_VALID_MASK) == 0,
    {
        proof {
            use_type_invariant(self);
        }
        self.0
    }

    /// Returns a copy with auto-focus on scroll set to `enabled`.
    #[must_use]
    pub const fn with_scroll_auto_focus(self, enabled: bool) -> (updated: Self)
        ensures
            updated.spec_wire_byte() == spec_set_bit(
                self.spec_wire_byte(),
                GESTURE_FLAG_SCROLL_AUTO_FOCUS,
                enabled,
            ),
            ((updated.spec_wire_byte() & GESTURE_FLAG_SCROLL_AUTO_FOCUS) != 0) == enabled,
            (updated.spec_wire_byte() & !GESTURE_FLAG_SCROLL_AUTO_FOCUS) == (self.spec_wire_byte()
                & !GESTURE_FLAG_SCROLL_AUTO_FOCUS),
    {
        proof {
            use_type_invariant(self);
            assert((GESTURE_FLAG_SCROLL_AUTO_FOCUS & !GESTURE_FLAGS_VALID_MASK) == 0)
                by (bit_vector);
            lemma_set_valid_flag(self.0, GESTURE_FLAG_SCROLL_AUTO_FOCUS, enabled);
        }
        Self(set_bit(self.0, GESTURE_FLAG_SCROLL_AUTO_FOCUS, enabled))
    }

    /// Returns a copy with scroll direction inversion set to `enabled`.
    #[must_use]
    pub const fn with_scroll_invert(self, enabled: bool) -> (updated: Self)
        ensures
            updated.spec_wire_byte() == spec_set_bit(
                self.spec_wire_byte(),
                GESTURE_FLAG_SCROLL_INVERT,
                enabled,
            ),
            ((updated.spec_wire_byte() & GESTURE_FLAG_SCROLL_INVERT) != 0) == enabled,
            (updated.spec_wire_byte() & !GESTURE_FLAG_SCROLL_INVERT) == (self.spec_wire_byte()
                & !GESTURE_FLAG_SCROLL_INVERT),
    {
        proof {
            use_type_invariant(self);
            assert((GESTURE_FLAG_SCROLL_INVERT & !GESTURE_FLAGS_VALID_MASK) == 0) by (bit_vector);
            lemma_set_valid_flag(self.0, GESTURE_FLAG_SCROLL_INVERT, enabled);
        }
        Self(set_bit(self.0, GESTURE_FLAG_SCROLL_INVERT, enabled))
    }

    /// Returns a copy with single-finger scroll set to `enabled`.
    #[must_use]
    pub const fn with_single_finger_scroll(self, enabled: bool) -> (updated: Self)
        ensures
            updated.spec_wire_byte() == spec_set_bit(
                self.spec_wire_byte(),
                GESTURE_FLAG_SINGLE_FINGER_SCROLL,
                enabled,
            ),
            ((updated.spec_wire_byte() & GESTURE_FLAG_SINGLE_FINGER_SCROLL) != 0) == enabled,
            (updated.spec_wire_byte() & !GESTURE_FLAG_SINGLE_FINGER_SCROLL) == (
            self.spec_wire_byte() & !GESTURE_FLAG_SINGLE_FINGER_SCROLL),
    {
        proof {
            use_type_invariant(self);
            assert((GESTURE_FLAG_SINGLE_FINGER_SCROLL & !GESTURE_FLAGS_VALID_MASK) == 0)
                by (bit_vector);
            lemma_set_valid_flag(self.0, GESTURE_FLAG_SINGLE_FINGER_SCROLL, enabled);
        }
        Self(set_bit(self.0, GESTURE_FLAG_SINGLE_FINGER_SCROLL, enabled))
    }

    /// Returns a copy with auto-focus on zoom gestures set to `enabled`.
    #[must_use]
    pub const fn with_zoom_auto_focus(self, enabled: bool) -> (updated: Self)
        ensures
            updated.spec_wire_byte() == spec_set_bit(
                self.spec_wire_byte(),
                GESTURE_FLAG_ZOOM_AUTO_FOCUS,
                enabled,
            ),
            ((updated.spec_wire_byte() & GESTURE_FLAG_ZOOM_AUTO_FOCUS) != 0) == enabled,
            (updated.spec_wire_byte() & !GESTURE_FLAG_ZOOM_AUTO_FOCUS) == (self.spec_wire_byte()
                & !GESTURE_FLAG_ZOOM_AUTO_FOCUS),
    {
        proof {
            use_type_invariant(self);
            assert((GESTURE_FLAG_ZOOM_AUTO_FOCUS & !GESTURE_FLAGS_VALID_MASK) == 0) by (bit_vector);
            lemma_set_valid_flag(self.0, GESTURE_FLAG_ZOOM_AUTO_FOCUS, enabled);
        }
        Self(set_bit(self.0, GESTURE_FLAG_ZOOM_AUTO_FOCUS, enabled))
    }

    /// Returns whether auto-focus on zoom gestures is enabled.
    #[must_use]
    pub const fn zoom_auto_focus(self) -> (enabled: bool)
        ensures
            enabled == ((self.spec_wire_byte() & GESTURE_FLAG_ZOOM_AUTO_FOCUS) != 0),
    {
        (self.0 & GESTURE_FLAG_ZOOM_AUTO_FOCUS) != 0_u8
    }
}

impl Default for GestureFlags {
    fn default() -> Self {
        Self::const_default()
    }
}

/// Controller gesture configuration serialized into feature report `0x1C`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GestureParams {
    /// Feature toggle bitmask.
    pub flags: GestureFlags,
    /// Hold duration before initiating drag.
    pub drag_hold_time: u8,
    /// Single-finger debounce duration.
    pub single_finger_debounce: u8,
    /// Multi-finger gesture debounce duration.
    pub gesture_debounce: u8,
    /// Panel rotation reported to the touch controller firmware.
    pub rotation: Rotation,
    /// Long-press duration before triggering secondary click.
    pub long_press_time: u8,
}

impl GestureParams {
    /// Returns the default gesture parameters for touch operation.
    #[must_use]
    pub const fn const_default() -> (params: Self)
        ensures
            params.flags.spec_wire_byte() == (GESTURE_FLAG_STYLUS_RIGHT_CLICK
                | GESTURE_FLAG_STYLUS_SCROLL | GESTURE_FLAG_SCROLL_AUTO_FOCUS
                | GESTURE_FLAG_ZOOM_AUTO_FOCUS),
            params.drag_hold_time == 4,
            params.single_finger_debounce == 16,
            params.gesture_debounce == 12,
            params.rotation == Rotation::Deg0,
            params.long_press_time == 60,
    {
        Self {
            flags: GestureFlags::const_default(),
            drag_hold_time: 4_u8,
            single_finger_debounce: 16_u8,
            gesture_debounce: 12_u8,
            rotation: Rotation::Deg0,
            long_press_time: 60_u8,
        }
    }
}

impl Default for GestureParams {
    fn default() -> Self {
        Self::const_default()
    }
}

/// Controller operating mode selected via feature report `0x21`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputMode {
    /// Standard USB HID fallback mode (`0x00`).
    StandardHid,
    /// Auxiliary controller mode 1 (`0x01`).
    Mode1,
    /// Auxiliary controller mode 2 (`0x02`).
    Mode2,
    /// Custom `macOS` multi-touch report mode (`0x05`).
    MacTouch,
}

impl InputMode {
    /// Decodes a wire byte into an `InputMode`.
    #[must_use]
    pub const fn from_wire_byte(byte: u8) -> (parsed: Option<Self>)
        ensures
            match parsed {
                Some(mode) => mode.spec_wire_byte() == byte,
                None => byte != 0x00 && byte != 0x01 && byte != 0x02 && byte != 0x05,
            },
    {
        match byte {
            0x00_u8 => Some(Self::StandardHid),
            0x01_u8 => Some(Self::Mode1),
            0x02_u8 => Some(Self::Mode2),
            0x05_u8 => Some(Self::MacTouch),
            _ => None,
        }
    }

    /// Specification mapping from `InputMode` to its wire byte.
    pub open spec fn spec_wire_byte(self) -> u8 {
        match self {
            Self::StandardHid => 0x00,
            Self::Mode1 => 0x01,
            Self::Mode2 => 0x02,
            Self::MacTouch => 0x05,
        }
    }

    /// Encodes an `InputMode` into its firmware wire byte.
    #[must_use]
    pub const fn wire_byte(self) -> (byte: u8)
        ensures
            byte == self.spec_wire_byte(),
    {
        match self {
            Self::StandardHid => 0x00_u8,
            Self::Mode1 => 0x01_u8,
            Self::Mode2 => 0x02_u8,
            Self::MacTouch => 0x05_u8,
        }
    }
}

/// Display rotation quadrant synchronized to the touch controller firmware.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Rotation {
    /// Landscape 0 degrees (`0`).
    Deg0,
    /// Portrait 90 degrees (`1`).
    Deg90,
    /// Landscape 180 degrees (`2`).
    Deg180,
    /// Portrait 270 degrees (`3`).
    Deg270,
}

impl Rotation {
    /// Maps a `CGDisplayRotation` angle in degrees (modulo 360) to a discrete quadrant.
    #[must_use]
    pub const fn from_degrees(degrees: i32) -> (rotation: Self)
        ensures
            ((degrees as int) % 360 == 90) ==> rotation == Self::Deg90,
            ((degrees as int) % 360 == 180) ==> rotation == Self::Deg180,
            ((degrees as int) % 360 == 270) ==> rotation == Self::Deg270,
            ((degrees as int) % 360 != 90 && (degrees as int) % 360 != 180 && (degrees as int) % 360
                != 270) ==> rotation == Self::Deg0,
    {
        let Some(norm) = degrees.checked_rem_euclid(360_i32) else {
            return Self::Deg0;
        };
        match norm {
            90_i32 => Self::Deg90,
            180_i32 => Self::Deg180,
            270_i32 => Self::Deg270,
            _ => Self::Deg0,
        }
    }

    /// Parses a firmware rotation byte (`0..=3`).
    #[must_use]
    pub const fn from_wire_byte(byte: u8) -> (parsed: Option<Self>)
        ensures
            match parsed {
                Some(rotation) => rotation.spec_wire_byte() == byte,
                None => byte > 3,
            },
    {
        match byte {
            0_u8 => Some(Self::Deg0),
            1_u8 => Some(Self::Deg90),
            2_u8 => Some(Self::Deg180),
            3_u8 => Some(Self::Deg270),
            _ => None,
        }
    }

    /// Returns whether this rotation swaps panel width and height (`90` or `270` degrees).
    #[must_use]
    pub const fn is_portrait_swap(self) -> (swapped: bool)
        ensures
            swapped == self.spec_is_portrait_swap(),
    {
        matches!(self, Self::Deg90 | Self::Deg270)
    }

    /// Specification predicate reporting whether this rotation swaps panel width and height.
    pub open spec fn spec_is_portrait_swap(self) -> bool {
        self == Self::Deg90 || self == Self::Deg270
    }

    /// Specification mapping from `Rotation` to its wire byte (`0..=3`).
    pub open spec fn spec_wire_byte(self) -> u8 {
        match self {
            Self::Deg0 => 0,
            Self::Deg90 => 1,
            Self::Deg180 => 2,
            Self::Deg270 => 3,
        }
    }

    /// Encodes a rotation quadrant into its wire byte (`0..=3`).
    #[must_use]
    pub const fn wire_byte(self) -> (byte: u8)
        ensures
            byte <= 3,
            byte == self.spec_wire_byte(),
    {
        match self {
            Self::Deg0 => 0_u8,
            Self::Deg90 => 1_u8,
            Self::Deg180 => 2_u8,
            Self::Deg270 => 3_u8,
        }
    }
}

/// Decoded payload of a 6-byte touch input report (`0x17`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TouchReport {
    /// Request to activate the window under the mapped pointer position.
    FocusUnderCursor {
        /// Raw controller X coordinate.
        raw_x: u16,
        /// Raw controller Y coordinate.
        raw_y: u16,
    },
    /// Pointer position and button contact report.
    Pointer {
        /// Pressed button, or `None` when released/hovering.
        button: Option<Button>,
        /// Raw controller X coordinate.
        raw_x: u16,
        /// Raw controller Y coordinate.
        raw_y: u16,
    },
}

/// Computes the 16-bit little-endian payload checksum over `report[2..62]`.
#[must_use]
pub fn checksum_payload(report: &[u8]) -> (sum: u16)
    requires
        report.len() >= GESTURE_REPORT_LEN,
    ensures
        sum as int == spec_sum_range(report@, 2, 62),
{
    let mut sum = 0_u16;
    let mut idx = 2_usize;
    while idx < 62_usize
        invariant
            report.len() >= GESTURE_REPORT_LEN,
            2 <= idx <= 62,
            sum as int == spec_sum_range(report@, 2, idx as int),
            sum as int <= (idx - 2) * 255,
        decreases 62 - idx,
    {
        proof {
            assert(spec_sum_range(report@, 2, idx as int + 1) == spec_sum_range(
                report@,
                2,
                idx as int,
            ) + report@[idx as int] as int);
        }
        #[expect(
						clippy::arithmetic_side_effects,
						clippy::indexing_slicing,
						reason = "Verus verifies 2 <= idx < 62 <= report.len() and sum <= 60 * 255 <= u16::MAX"
				)]
        {
            sum += u16::from(report[idx]);
            idx += 1_usize;
        }
    }
    sum
}

/// Decodes and validates a 64-byte gesture feature report (`0x1C`).
#[expect(
		clippy::indexing_slicing,
		clippy::missing_asserts_for_indexing,
		reason = "Verus verifies slice length >= 64 before indexing fixed wire offsets"
)]
#[must_use]
pub fn decode_gesture_report(report: &[u8]) -> (parsed: Option<GestureParams>)
    ensures
        match parsed {
            Some(params) => report.len() >= GESTURE_REPORT_LEN && report[0] == GESTURE_REPORT_ID
                && report[1] == GESTURE_PAYLOAD_LEN && report[2] == params.flags.spec_wire_byte()
                && report[3] == params.drag_hold_time && report[4] == params.single_finger_debounce
                && report[5] == params.gesture_debounce && report[6]
                == params.rotation.spec_wire_byte() && report[7] == params.long_press_time
                && spec_u16_le(report[62], report[63]) as int == spec_sum_range(report@, 2, 62),
            None => report.len() < GESTURE_REPORT_LEN || report[0] != GESTURE_REPORT_ID || report[1]
                != GESTURE_PAYLOAD_LEN || (report[2] & !GESTURE_FLAGS_VALID_MASK) != 0 || report[6]
                > 3 || spec_u16_le(report[62], report[63]) as int != spec_sum_range(report@, 2, 62),
        },
{
    if report.len() < GESTURE_REPORT_LEN {
        return None;
    }
    if report[0_usize] != GESTURE_REPORT_ID || report[1_usize] != GESTURE_PAYLOAD_LEN {
        return None;
    }
    let flags = GestureFlags::from_wire_byte(report[2_usize])?;
    let rotation = Rotation::from_wire_byte(report[6_usize])?;

    let expected_checksum = checksum_payload(report);
    let wire_checksum = u16_from_le(report[62_usize], report[63_usize]);
    if expected_checksum != wire_checksum {
        return None;
    }
    Some(
        GestureParams {
            flags,
            drag_hold_time: report[3_usize],
            single_finger_debounce: report[4_usize],
            gesture_debounce: report[5_usize],
            rotation,
            long_press_time: report[7_usize],
        },
    )
}

/// Decodes a 3-byte input mode feature report (`0x21`).
#[expect(
		clippy::indexing_slicing,
		clippy::missing_asserts_for_indexing,
		reason = "Verus verifies slice length >= 3 before indexing fixed wire offsets"
)]
#[must_use]
pub const fn decode_mode_report(report: &[u8]) -> (parsed: Option<InputMode>)
    ensures
        match parsed {
            Some(mode) => report.len() >= MODE_REPORT_LEN && report[0] == MODE_REPORT_ID
                && report[1] == mode.spec_wire_byte() && report[2] == 0x00,
            None => report.len() < MODE_REPORT_LEN || report[0] != MODE_REPORT_ID || report[2]
                != 0x00 || (report[1] != 0x00 && report[1] != 0x01 && report[1] != 0x02 && report[1]
                != 0x05),
        },
{
    if report.len() < MODE_REPORT_LEN {
        return None;
    }
    if report[0_usize] != MODE_REPORT_ID || report[2_usize] != 0x00_u8 {
        return None;
    }
    InputMode::from_wire_byte(report[1_usize])
}

/// Decodes a touch input report (`0x17`) from a raw HID byte slice.
#[expect(
		clippy::indexing_slicing,
		clippy::missing_asserts_for_indexing,
		reason = "Verus verifies slice length >= 6 before indexing fixed wire offsets"
)]
#[must_use]
pub const fn decode_touch_report(report: &[u8]) -> (parsed: Option<TouchReport>)
    ensures
        parsed == spec_decode_touch_report(report@),
{
    if report.len() < TOUCH_REPORT_LEN || report[0_usize] != TOUCH_REPORT_ID {
        return None;
    }
    let flags = report[1_usize];
    let raw_x = u16_from_le(report[2_usize], report[3_usize]);
    let raw_y = u16_from_le(report[4_usize], report[5_usize]);
    if flags == TOUCH_FLAG_FOCUS_WINDOW {
        return Some(TouchReport::FocusUnderCursor { raw_x, raw_y });
    }
    let button = match flags & TOUCH_FLAG_BUTTON_MASK {
        0_u8 => None,
        2_u8 => Some(Button::Secondary),
        _ => Some(Button::Primary),
    };
    Some(TouchReport::Pointer { button, raw_x, raw_y })
}

/// Encodes gesture parameters into a 64-byte feature report (`0x1C`) with checksum.
#[must_use]
pub fn encode_gesture_report(params: GestureParams) -> (report: [u8; GESTURE_REPORT_LEN])
    ensures
        report[0] == GESTURE_REPORT_ID,
        report[1] == GESTURE_PAYLOAD_LEN,
        report[2] == params.flags.spec_wire_byte(),
        (report[2] & !GESTURE_FLAGS_VALID_MASK) == 0,
        report[3] == params.drag_hold_time,
        report[4] == params.single_finger_debounce,
        report[5] == params.gesture_debounce,
        report[6] == params.rotation.spec_wire_byte(),
        report[7] == params.long_press_time,
        forall|pos: int| 8 <= pos < 62 ==> report@[pos] == 0,
        spec_u16_le(report[62], report[63]) as int == spec_sum_range(report@, 2, 62),
{
    let mut report = [0_u8;GESTURE_REPORT_LEN];
    report[0_usize] = GESTURE_REPORT_ID;
    report[1_usize] = GESTURE_PAYLOAD_LEN;
    report[2_usize] = params.flags.wire_byte();
    report[3_usize] = params.drag_hold_time;
    report[4_usize] = params.single_finger_debounce;
    report[5_usize] = params.gesture_debounce;
    report[6_usize] = params.rotation.wire_byte();
    report[7_usize] = params.long_press_time;

    let sum = checksum_payload(&report);
    let ghost pre_report = report@;
    let lo_byte = (sum & 0x00FF_u16) as u8;
    let hi_byte = (sum >> 8_u16) as u8;
    report[62_usize] = lo_byte;
    report[63_usize] = hi_byte;

    proof {
        lemma_sum_range_eq(pre_report, report@, 2, 62);
        assert(((lo_byte as u16) | ((hi_byte as u16) << 8_u16)) == sum) by (bit_vector)
            requires
                lo_byte == (sum & 0x00FF_u16) as u8,
                hi_byte == (sum >> 8_u16) as u8,
        ;
    }

    report
}

/// Encodes an `InputMode` into a 3-byte feature report (`0x21`).
#[must_use]
pub const fn encode_mode_report(mode: InputMode) -> (report: [u8; MODE_REPORT_LEN])
    ensures
        report[0] == MODE_REPORT_ID,
        report[1] == mode.spec_wire_byte(),
        report[2] == 0x00,
{
    [MODE_REPORT_ID, mode.wire_byte(), 0x00_u8]
}

proof fn lemma_set_valid_flag(prev: u8, mask: u8, enabled: bool)
    requires
        (prev & !GESTURE_FLAGS_VALID_MASK) == 0,
        (mask & !GESTURE_FLAGS_VALID_MASK) == 0,
        mask != 0,
    ensures
        (spec_set_bit(prev, mask, enabled) & !GESTURE_FLAGS_VALID_MASK) == 0,
        ((spec_set_bit(prev, mask, enabled) & mask) != 0) == enabled,
        (spec_set_bit(prev, mask, enabled) & !mask) == (prev & !mask),
{
    let updated = spec_set_bit(prev, mask, enabled);
    assert((updated & !GESTURE_FLAGS_VALID_MASK) == 0 && (((updated & mask) != 0) == enabled) && ((
    updated & !mask) == (prev & !mask))) by (bit_vector)
        requires
            (prev & !GESTURE_FLAGS_VALID_MASK) == 0,
            (mask & !GESTURE_FLAGS_VALID_MASK) == 0,
            mask != 0,
            updated == if enabled {
                prev | mask
            } else {
                prev & !mask
            },
    ;
}

proof fn lemma_sum_range_eq(lhs: Seq<u8>, rhs: Seq<u8>, lo: int, hi: int)
    requires
        lo <= hi,
        forall|pos: int| lo <= pos < hi ==> lhs[pos] == rhs[pos],
    ensures
        spec_sum_range(lhs, lo, hi) == spec_sum_range(rhs, lo, hi),
    decreases hi - lo,
{
    if hi > lo {
        lemma_sum_range_eq(lhs, rhs, lo, hi - 1);
    }
}

#[cfg(verus_only)]
#[expect(dead_code, reason = "Verus-only codec roundtrip verification harness")]
fn roundtrip_gesture_params(params: GestureParams) -> (decoded: Option<GestureParams>)
    ensures
        decoded == Some(params),
{
    let report = encode_gesture_report(params);
    decode_gesture_report(&report)
}

#[cfg(verus_only)]
#[expect(dead_code, reason = "Verus-only codec roundtrip verification harness")]
const fn roundtrip_input_mode(mode: InputMode) -> (decoded: Option<InputMode>)
    ensures
        decoded == Some(mode),
{
    let report = encode_mode_report(mode);
    decode_mode_report(&report)
}

const fn set_bit(bits: u8, mask: u8, enabled: bool) -> (updated: u8)
    ensures
        updated == spec_set_bit(bits, mask, enabled),
{
    if enabled {
        bits | mask
    } else {
        bits & !mask
    }
}

/// Specification of touch input report (`0x17`) decoding.
pub open spec fn spec_decode_touch_report(report: Seq<u8>) -> Option<TouchReport> {
    if report.len() < TOUCH_REPORT_LEN || report[0] != TOUCH_REPORT_ID {
        None
    } else {
        let flags = report[1];
        let raw_x = spec_u16_le(report[2], report[3]);
        let raw_y = spec_u16_le(report[4], report[5]);
        if flags == TOUCH_FLAG_FOCUS_WINDOW {
            Some(TouchReport::FocusUnderCursor { raw_x, raw_y })
        } else {
            let button = match flags & TOUCH_FLAG_BUTTON_MASK {
                0 => None,
                2 => Some(Button::Secondary),
                _ => Some(Button::Primary),
            };
            Some(TouchReport::Pointer { button, raw_x, raw_y })
        }
    }
}

/// Specification of setting or clearing a bitmask within a byte.
pub open spec fn spec_set_bit(bits: u8, mask: u8, enabled: bool) -> u8 {
    if enabled {
        bits | mask
    } else {
        bits & !mask
    }
}

/// Recursive specification of the byte sum over `buf[lo..hi]`.
pub open spec fn spec_sum_range(buf: Seq<u8>, lo: int, hi: int) -> int
    decreases hi - lo,
{
    if hi <= lo {
        0
    } else {
        spec_sum_range(buf, lo, hi - 1) + buf[hi - 1] as int
    }
}

/// Specification of little-endian `u16` reconstruction from two bytes.
pub open spec fn spec_u16_le(lo: u8, hi: u8) -> u16 {
    (lo as u16) | ((hi as u16) << 8_u16)
}

const fn u16_from_le(lo: u8, hi: u8) -> (value: u16)
    ensures
        value == spec_u16_le(lo, hi),
{
    (lo as u16) | ((hi as u16) << 8_u16)
}

} // verus!
