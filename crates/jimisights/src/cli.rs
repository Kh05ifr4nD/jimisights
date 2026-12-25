//! Zero-allocation byte-slice command-line parser for the touch driver.
#![forbid(unsafe_code)]

use jimisights_core::protocol::{DISPLAY_MODEL_ID, DISPLAY_VENDOR_ID, GestureParams};

const HELP_BYTES: &[u8] = concat!(
	"Usage: jimisights [OPTIONS]\n\n",
	"Options:\n",
	"  --drag-hold-time <0..255>         Hold time before drag (default: 4)\n",
	"  --single-finger-debounce <0..255> Single-finger debounce (default: 16)\n",
	"  --gesture-debounce <0..255>       Gesture debounce (default: 12)\n",
	"  --long-press-time <0..255>        Long-press right-click time (default: 60)\n",
	"  --single-finger-scroll            Enable single-finger scroll mode\n",
	"  --no-single-finger-scroll         Disable single-finger scroll mode (default)\n",
	"  --scroll-invert                   Invert touch scroll direction\n",
	"  --no-scroll-invert                Use natural scroll direction (default)\n",
	"  --scroll-auto-focus               Focus window under cursor on scroll (default)\n",
	"  --no-scroll-auto-focus            Disable auto-focus on scroll\n",
	"  --zoom-auto-focus                 Focus window under cursor on zoom (default)\n",
	"  --no-zoom-auto-focus              Disable auto-focus on zoom\n",
	"  --display-vendor <id>             Display vendor ID, decimal or 0x hex (default: 0x0D41)\n",
	"  --display-model <id>              Display model ID, decimal or 0x hex (default: 0x0113)\n",
	"  -V, --version                     Print version\n",
	"  -h, --help                        Print help\n",
)
.as_bytes();

/// Parsed command-line action.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CliAction {
	/// Run the headless HID touch driver with `config`.
	Run(DriverConfig),
	/// Print brief usage text and exit.
	ShowHelp,
	/// Print binary version and exit.
	ShowVersion,
}

/// CLI argument parsing error borrowing directly from `argv`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CliError<'arg> {
	/// A flag requiring a value was given without one.
	MissingValue(&'arg [u8]),
	/// A flag value failed numeric parsing.
	InvalidValue {
		/// Flag name bytes.
		flag: &'arg [u8],
		/// Rejected value bytes.
		value: &'arg [u8],
	},
	/// Unrecognized flag or positional argument.
	UnknownArgument(&'arg [u8]),
}

/// Runtime driver parameters parsed from CLI flags.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct DriverConfig {
	/// Target display `CoreGraphics` vendor identifier.
	pub(crate) display_vendor: u32,
	/// Target display `CoreGraphics` model identifier.
	pub(crate) display_model: u32,
	/// Touch controller gesture parameters.
	pub(crate) gesture: GestureParams,
}

impl DriverConfig {
	/// Returns default driver settings matching the `Catsights` panel.
	#[must_use]
	pub(crate) const fn default_config() -> Self {
		Self {
			display_vendor: DISPLAY_VENDOR_ID,
			display_model: DISPLAY_MODEL_ID,
			gesture: GestureParams::default_params(),
		}
	}
}

/// Returns concise CLI usage help bytes.
#[must_use]
pub(crate) const fn help_bytes() -> &'static [u8] {
	HELP_BYTES
}

/// Parses command-line argument slices excluding `argv[0]`.
///
/// # Errors
///
/// Returns [`CliError`] if an unknown flag is supplied or a flag value is missing or malformed.
pub(crate) fn parse_args<'arg, Iter>(mut iter: Iter) -> Result<CliAction, CliError<'arg>>
where
	Iter: Iterator<Item = &'arg [u8]>,
{
	let mut config = DriverConfig::default_config();
	while let Some(arg) = iter.next() {
		match arg {
			b"-h" | b"--help" => return Ok(CliAction::ShowHelp),
			b"-V" | b"--version" => return Ok(CliAction::ShowVersion),
			b"--single-finger-scroll" => {
				config.gesture.flags = config.gesture.flags.with_single_finger_scroll(true);
			}
			b"--no-single-finger-scroll" => {
				config.gesture.flags = config.gesture.flags.with_single_finger_scroll(false);
			}
			b"--scroll-invert" => {
				config.gesture.flags = config.gesture.flags.with_scroll_invert(true);
			}
			b"--no-scroll-invert" => {
				config.gesture.flags = config.gesture.flags.with_scroll_invert(false);
			}
			b"--scroll-auto-focus" => {
				config.gesture.flags = config.gesture.flags.with_scroll_auto_focus(true);
			}
			b"--no-scroll-auto-focus" => {
				config.gesture.flags = config.gesture.flags.with_scroll_auto_focus(false);
			}
			b"--zoom-auto-focus" => {
				config.gesture.flags = config.gesture.flags.with_zoom_auto_focus(true);
			}
			b"--no-zoom-auto-focus" => {
				config.gesture.flags = config.gesture.flags.with_zoom_auto_focus(false);
			}
			b"--drag-hold-time" => {
				config.gesture.start_drag_hold_time = parse_u8_flag(arg, iter.next())?;
			}
			b"--single-finger-debounce" => {
				config.gesture.single_finger_debounce_time = parse_u8_flag(arg, iter.next())?;
			}
			b"--gesture-debounce" => {
				config.gesture.gesture_debounce_time = parse_u8_flag(arg, iter.next())?;
			}
			b"--long-press-time" => {
				config.gesture.long_press_right_click_time = parse_u8_flag(arg, iter.next())?;
			}
			b"--display-vendor" => {
				config.display_vendor = parse_u32_flag(arg, iter.next())?;
			}
			b"--display-model" => {
				config.display_model = parse_u32_flag(arg, iter.next())?;
			}
			_ => return Err(CliError::UnknownArgument(arg)),
		}
	}
	Ok(CliAction::Run(config))
}

fn parse_u32_bytes(bytes: &[u8]) -> Option<u32> {
	let (digits, radix) = bytes
		.strip_prefix(b"0x")
		.or_else(|| bytes.strip_prefix(b"0X"))
		.map_or((bytes, 10_u32), |hex| (hex, 16_u32));
	if digits.is_empty() {
		return None;
	}
	let mut acc = 0_u32;
	for &byte in digits {
		let digit = match byte {
			b'0'..=b'9' => u32::from(byte.wrapping_sub(b'0')),
			b'a'..=b'f' if radix == 16_u32 => {
				u32::from(byte.wrapping_sub(b'a')).checked_add(10_u32)?
			}
			b'A'..=b'F' if radix == 16_u32 => {
				u32::from(byte.wrapping_sub(b'A')).checked_add(10_u32)?
			}
			_ => return None,
		};
		acc = acc.checked_mul(radix)?.checked_add(digit)?;
	}
	Some(acc)
}

fn parse_u32_flag<'arg>(
	flag: &'arg [u8], raw_value: Option<&'arg [u8]>,
) -> Result<u32, CliError<'arg>> {
	let Some(value) = raw_value else {
		return Err(CliError::MissingValue(flag));
	};
	parse_u32_bytes(value).ok_or(CliError::InvalidValue { flag, value })
}

fn parse_u8_flag<'arg>(
	flag: &'arg [u8], raw_value: Option<&'arg [u8]>,
) -> Result<u8, CliError<'arg>> {
	let Some(value) = raw_value else {
		return Err(CliError::MissingValue(flag));
	};
	if value.is_empty() {
		return Err(CliError::InvalidValue { flag, value });
	}
	let mut acc = 0_u8;
	for &byte in value {
		if !byte.is_ascii_digit() {
			return Err(CliError::InvalidValue { flag, value });
		}
		let digit = byte.wrapping_sub(b'0');
		let Some(next) = acc.checked_mul(10_u8).and_then(|val| val.checked_add(digit)) else {
			return Err(CliError::InvalidValue { flag, value });
		};
		acc = next;
	}
	Ok(acc)
}
