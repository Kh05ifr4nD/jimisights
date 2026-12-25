//! Zero-allocation byte-slice command-line parser for the touch driver.
#![forbid(unsafe_code)]

use jimisights_core::protocol::GestureParams;

const DEFAULT_DISPLAY_MODEL: u32 = 0x0113_u32;
const DEFAULT_DISPLAY_VENDOR: u32 = 0x0D41_u32;
static FLAG_TABLE: [(&[u8], FlagSpec); 18] = [
	(b"-h", FlagSpec::Help),
	(b"--help", FlagSpec::Help),
	(b"-V", FlagSpec::Version),
	(b"--version", FlagSpec::Version),
	(b"--single-finger-scroll", FlagSpec::SingleFingerScroll(true)),
	(
		b"--no-single-finger-scroll",
		FlagSpec::SingleFingerScroll(false),
	),
	(b"--scroll-invert", FlagSpec::ScrollInvert(true)),
	(b"--no-scroll-invert", FlagSpec::ScrollInvert(false)),
	(b"--scroll-auto-focus", FlagSpec::ScrollAutoFocus(true)),
	(b"--no-scroll-auto-focus", FlagSpec::ScrollAutoFocus(false)),
	(b"--zoom-auto-focus", FlagSpec::ZoomAutoFocus(true)),
	(b"--no-zoom-auto-focus", FlagSpec::ZoomAutoFocus(false)),
	(b"--drag-hold-time", FlagSpec::DragHoldTime),
	(b"--single-finger-debounce", FlagSpec::SingleFingerDebounce),
	(b"--gesture-debounce", FlagSpec::GestureDebounce),
	(b"--long-press-time", FlagSpec::LongPressTime),
	(b"--display-vendor", FlagSpec::DisplayVendor),
	(b"--display-model", FlagSpec::DisplayModel),
];
const HELP_BYTES: &[u8] = concat!(
	"Usage: jimisights [OPTIONS]\n\n",
	"Options:\n",
	"  --drag-hold-time <0..=255>         Hold time before drag (default: 4)\n",
	"  --single-finger-debounce <0..=255> Single-finger debounce (default: 16)\n",
	"  --gesture-debounce <0..=255>       Gesture debounce (default: 12)\n",
	"  --long-press-time <0..=255>        Long-press right-click time (default: 60)\n",
	"  --single-finger-scroll             Enable single-finger scroll mode\n",
	"  --no-single-finger-scroll          Disable single-finger scroll mode (default)\n",
	"  --scroll-invert                    Invert touch scroll direction\n",
	"  --no-scroll-invert                 Use natural scroll direction (default)\n",
	"  --scroll-auto-focus                Focus window under cursor on scroll (default)\n",
	"  --no-scroll-auto-focus             Disable auto-focus on scroll\n",
	"  --zoom-auto-focus                  Focus window under cursor on zoom (default)\n",
	"  --no-zoom-auto-focus               Disable auto-focus on zoom\n",
	"  --display-vendor <id>              Display vendor ID, decimal or 0x hex (default: 0x0D41)\n",
	"  --display-model <id>               Display model ID, decimal or 0x hex (default: 0x0113)\n",
	"  -V, --version                      Print version\n",
	"  -h, --help                         Print help\n",
)
.as_bytes();

/// Parsed command-line action.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Action {
	/// Run the headless HID touch driver with `config`.
	Run(Config),
	/// Print brief usage text and exit.
	ShowHelp,
	/// Print binary version and exit.
	ShowVersion,
}

/// Runtime driver parameters parsed from CLI flags.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Config {
	/// Target display `CoreGraphics` vendor identifier.
	pub(crate) display_vendor: u32,
	/// Target display `CoreGraphics` model identifier.
	pub(crate) display_model: u32,
	/// Whether display vendor or model was explicitly overridden on the CLI.
	pub(crate) explicit_display: bool,
	/// Touch controller gesture parameters.
	pub(crate) gesture: GestureParams,
}

impl Config {
	/// Returns default driver settings matching the `Catsights` panel.
	#[must_use]
	pub(crate) const fn const_default() -> Self {
		Self {
			display_vendor: DEFAULT_DISPLAY_VENDOR,
			display_model: DEFAULT_DISPLAY_MODEL,
			explicit_display: false,
			gesture: GestureParams::const_default(),
		}
	}
}

impl Default for Config {
	fn default() -> Self {
		Self::const_default()
	}
}

/// CLI argument parsing error borrowing directly from `argv`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Error<'arg> {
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

#[derive(Clone, Copy)]
enum FlagSpec {
	Help,
	Version,
	SingleFingerScroll(bool),
	ScrollInvert(bool),
	ScrollAutoFocus(bool),
	ZoomAutoFocus(bool),
	DragHoldTime,
	SingleFingerDebounce,
	GestureDebounce,
	LongPressTime,
	DisplayVendor,
	DisplayModel,
}

impl FlagSpec {
	const fn takes_value(self) -> bool {
		matches!(
			self,
			Self::DragHoldTime
				| Self::SingleFingerDebounce
				| Self::GestureDebounce
				| Self::LongPressTime
				| Self::DisplayVendor
				| Self::DisplayModel
		)
	}
}

/// Returns concise CLI usage help bytes.
#[must_use]
pub(crate) const fn help_bytes() -> &'static [u8] {
	HELP_BYTES
}

fn lookup_flag(name: &[u8]) -> Option<FlagSpec> {
	for &(candidate, spec) in &FLAG_TABLE {
		if candidate == name {
			return Some(spec);
		}
	}
	None
}

/// Parses command-line argument slices excluding `argv[0]`.
///
/// # Errors
///
/// Returns [`Error`] if an unknown flag is supplied or a flag value is missing or malformed.
#[cold]
#[inline(never)]
pub(crate) fn parse_args<'arg, Iter>(mut iter: Iter) -> Result<Action, Error<'arg>>
where
	Iter: Iterator<Item = &'arg [u8]>,
{
	let mut config = Config::const_default();
	while let Some(arg) = iter.next() {
		let (flag, inline_val) = split_flag_value(arg);
		let Some(spec) = lookup_flag(flag) else {
			return Err(Error::UnknownArgument(arg));
		};
		let next_val = if spec.takes_value() {
			inline_val.or_else(|| iter.next())
		} else if inline_val.is_some() {
			return Err(Error::UnknownArgument(arg));
		} else {
			None
		};
		match spec {
			FlagSpec::Help => return Ok(Action::ShowHelp),
			FlagSpec::Version => return Ok(Action::ShowVersion),
			FlagSpec::SingleFingerScroll(enabled) => {
				config.gesture.flags = config.gesture.flags.with_single_finger_scroll(enabled);
			}
			FlagSpec::ScrollInvert(enabled) => {
				config.gesture.flags = config.gesture.flags.with_scroll_invert(enabled);
			}
			FlagSpec::ScrollAutoFocus(enabled) => {
				config.gesture.flags = config.gesture.flags.with_scroll_auto_focus(enabled);
			}
			FlagSpec::ZoomAutoFocus(enabled) => {
				config.gesture.flags = config.gesture.flags.with_zoom_auto_focus(enabled);
			}
			FlagSpec::DragHoldTime
			| FlagSpec::SingleFingerDebounce
			| FlagSpec::GestureDebounce
			| FlagSpec::LongPressTime => {
				let parsed = parse_u8_flag(flag, next_val)?;
				match spec {
					FlagSpec::DragHoldTime => config.gesture.drag_hold_time = parsed,
					FlagSpec::SingleFingerDebounce => config.gesture.single_finger_debounce = parsed,
					FlagSpec::GestureDebounce => config.gesture.gesture_debounce = parsed,
					FlagSpec::LongPressTime => config.gesture.long_press_time = parsed,
					FlagSpec::Help
					| FlagSpec::Version
					| FlagSpec::SingleFingerScroll(_)
					| FlagSpec::ScrollInvert(_)
					| FlagSpec::ScrollAutoFocus(_)
					| FlagSpec::ZoomAutoFocus(_)
					| FlagSpec::DisplayVendor
					| FlagSpec::DisplayModel => {}
				}
			}
			FlagSpec::DisplayVendor | FlagSpec::DisplayModel => {
				let parsed = parse_u32_flag(flag, next_val)?;
				if matches!(spec, FlagSpec::DisplayVendor) {
					config.display_vendor = parsed;
				} else {
					config.display_model = parsed;
				}
				config.explicit_display = true;
			}
		}
	}
	Ok(Action::Run(config))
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
) -> Result<u32, Error<'arg>> {
	let Some(value) = raw_value else {
		return Err(Error::MissingValue(flag));
	};
	parse_u32_bytes(value).ok_or(Error::InvalidValue { flag, value })
}

fn parse_u8_flag<'arg>(
	flag: &'arg [u8], raw_value: Option<&'arg [u8]>,
) -> Result<u8, Error<'arg>> {
	let Some(value) = raw_value else {
		return Err(Error::MissingValue(flag));
	};
	if value.is_empty() {
		return Err(Error::InvalidValue { flag, value });
	}
	let mut acc = 0_u8;
	for &byte in value {
		if !byte.is_ascii_digit() {
			return Err(Error::InvalidValue { flag, value });
		}
		let digit = byte.wrapping_sub(b'0');
		let Some(next) = acc.checked_mul(10_u8).and_then(|val| val.checked_add(digit)) else {
			return Err(Error::InvalidValue { flag, value });
		};
		acc = next;
	}
	Ok(acc)
}

fn split_flag_value(arg: &[u8]) -> (&[u8], Option<&[u8]>) {
	if let Some(eq_idx) = arg.iter().position(|&byte| byte == b'=')
		&& let (Some(flag), Some(rest)) =
			(arg.get(..eq_idx), arg.get(eq_idx.saturating_add(1_usize)..))
	{
		return (flag, Some(rest));
	}
	(arg, None)
}
