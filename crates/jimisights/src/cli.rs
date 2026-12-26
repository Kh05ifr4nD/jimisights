#![forbid(unsafe_code)]

use jimisights_core::protocol::GestureParams;

const DEFAULT_DISPLAY_MODEL: u32 = 0x0113_u32;
const DEFAULT_DISPLAY_VENDOR: u32 = 0x0D41_u32;
static FLAG_ENTRIES: [FlagEntry; 18] = [
	FlagEntry::try_new(b"-h", FlagSpec::Help).expect("flag missing from HELP_BYTES"),
	FlagEntry::try_new(b"--help", FlagSpec::Help).expect("flag missing from HELP_BYTES"),
	FlagEntry::try_new(b"-V", FlagSpec::Version).expect("flag missing from HELP_BYTES"),
	FlagEntry::try_new(b"--version", FlagSpec::Version).expect("flag missing from HELP_BYTES"),
	FlagEntry::try_new(
		b"--single-finger-scroll",
		FlagSpec::Bool(BoolOption::SingleFingerScroll, true),
	)
	.expect("flag missing from HELP_BYTES"),
	FlagEntry::try_new(
		b"--no-single-finger-scroll",
		FlagSpec::Bool(BoolOption::SingleFingerScroll, false),
	)
	.expect("flag missing from HELP_BYTES"),
	FlagEntry::try_new(
		b"--scroll-invert",
		FlagSpec::Bool(BoolOption::ScrollInvert, true),
	)
	.expect("flag missing from HELP_BYTES"),
	FlagEntry::try_new(
		b"--no-scroll-invert",
		FlagSpec::Bool(BoolOption::ScrollInvert, false),
	)
	.expect("flag missing from HELP_BYTES"),
	FlagEntry::try_new(
		b"--scroll-auto-focus",
		FlagSpec::Bool(BoolOption::ScrollAutoFocus, true),
	)
	.expect("flag missing from HELP_BYTES"),
	FlagEntry::try_new(
		b"--no-scroll-auto-focus",
		FlagSpec::Bool(BoolOption::ScrollAutoFocus, false),
	)
	.expect("flag missing from HELP_BYTES"),
	FlagEntry::try_new(
		b"--zoom-auto-focus",
		FlagSpec::Bool(BoolOption::ZoomAutoFocus, true),
	)
	.expect("flag missing from HELP_BYTES"),
	FlagEntry::try_new(
		b"--no-zoom-auto-focus",
		FlagSpec::Bool(BoolOption::ZoomAutoFocus, false),
	)
	.expect("flag missing from HELP_BYTES"),
	FlagEntry::try_new(b"--drag-hold-time", FlagSpec::U8(U8Option::DragHoldTime))
		.expect("flag missing from HELP_BYTES"),
	FlagEntry::try_new(
		b"--single-finger-debounce",
		FlagSpec::U8(U8Option::SingleFingerDebounce),
	)
	.expect("flag missing from HELP_BYTES"),
	FlagEntry::try_new(b"--gesture-debounce", FlagSpec::U8(U8Option::GestureDebounce))
		.expect("flag missing from HELP_BYTES"),
	FlagEntry::try_new(b"--long-press-time", FlagSpec::U8(U8Option::LongPressTime))
		.expect("flag missing from HELP_BYTES"),
	FlagEntry::try_new(b"--display-vendor", FlagSpec::U32(U32Option::Vendor))
		.expect("flag missing from HELP_BYTES"),
	FlagEntry::try_new(b"--display-model", FlagSpec::U32(U32Option::Model))
		.expect("flag missing from HELP_BYTES"),
];
pub(crate) const HELP_BYTES: &[u8] = concat!(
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

pub(crate) enum Action {
	Run(Config),
	ShowHelp,
	ShowVersion,
}

#[derive(Clone, Copy)]
enum BoolOption {
	SingleFingerScroll,
	ScrollInvert,
	ScrollAutoFocus,
	ZoomAutoFocus,
}

pub(crate) struct Config {
	pub(crate) display_vendor: u32,
	pub(crate) display_model: u32,
	pub(crate) explicit_display: bool,
	pub(crate) gesture: GestureParams,
}

impl Config {
	const fn const_default() -> Self {
		Self {
			display_vendor: DEFAULT_DISPLAY_VENDOR,
			display_model: DEFAULT_DISPLAY_MODEL,
			explicit_display: false,
			gesture: GestureParams::const_default(),
		}
	}
}

pub(crate) enum Error<'arg> {
	MissingValue(&'arg [u8]),
	InvalidValue {
		flag: &'arg [u8],
		value: &'arg [u8],
	},
	UnknownArgument(&'arg [u8]),
}

#[derive(Clone, Copy)]
struct FlagEntry {
	offset: u16,
	len: u8,
	spec: FlagSpec,
}

impl FlagEntry {
	const fn try_new(needle: &[u8], spec: FlagSpec) -> Option<Self> {
		match find_help_span(needle) {
			Some((offset, len)) => Some(Self {
				offset,
				len,
				spec,
			}),
			None => None,
		}
	}
}

#[derive(Clone, Copy)]
enum FlagSpec {
	Help,
	Version,
	Bool(BoolOption, bool),
	U8(U8Option),
	U32(U32Option),
}

impl FlagSpec {
	const fn takes_value(self) -> bool {
		matches!(self, Self::U8(_) | Self::U32(_))
	}
}

#[derive(Clone, Copy)]
enum U32Option {
	Vendor,
	Model,
}

#[derive(Clone, Copy)]
enum U8Option {
	DragHoldTime,
	SingleFingerDebounce,
	GestureDebounce,
	LongPressTime,
}

const fn find_help_span(needle: &[u8]) -> Option<(u16, u8)> {
	let hay = HELP_BYTES;
	let mut idx = 1_usize;
	while let Some(end) = idx.checked_add(needle.len())
		&& end <= hay.len()
	{
		#[expect(
			clippy::indexing_slicing,
			reason = "Loop starts at idx = 1 and bounds end <= hay.len()"
		)]
		let boundary_ok = hay[idx.saturating_sub(1_usize)] == b' '
			&& (end == hay.len() || hay[end] == b' ' || hay[end] == b',');
		if boundary_ok && slice_eq_at(hay, idx, needle) {
			#[expect(
				clippy::cast_possible_truncation,
				reason = "HELP_BYTES is under 2 KiB and flag tokens are under 32 bytes"
			)]
			return Some((idx as u16, needle.len() as u8));
		}
		idx = idx.saturating_add(1_usize);
	}
	None
}

#[cold]
#[inline(never)]
fn lookup_flag(name: &[u8]) -> Option<FlagSpec> {
	for entry in &FLAG_ENTRIES {
		if name.len() != usize::from(entry.len) {
			continue;
		}
		let start = usize::from(entry.offset);
		let Some(span) = HELP_BYTES.get(start..start.saturating_add(name.len())) else {
			continue;
		};
		let mut matched = true;
		for (&lhs, &rhs) in span.iter().zip(name.iter()) {
			if lhs != rhs {
				matched = false;
				break;
			}
		}
		if matched {
			return Some(entry.spec);
		}
	}
	None
}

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
			FlagSpec::Bool(opt, enabled) => {
				config.gesture.flags = match opt {
					BoolOption::SingleFingerScroll => {
						config.gesture.flags.with_single_finger_scroll(enabled)
					}
					BoolOption::ScrollInvert => config.gesture.flags.with_scroll_invert(enabled),
					BoolOption::ScrollAutoFocus => config.gesture.flags.with_scroll_auto_focus(enabled),
					BoolOption::ZoomAutoFocus => config.gesture.flags.with_zoom_auto_focus(enabled),
				};
			}
			FlagSpec::U8(opt) => {
				let parsed = parse_u8_flag(flag, next_val)?;
				match opt {
					U8Option::DragHoldTime => config.gesture.drag_hold_time = parsed,
					U8Option::SingleFingerDebounce => {
						config.gesture.single_finger_debounce = parsed;
					}
					U8Option::GestureDebounce => config.gesture.gesture_debounce = parsed,
					U8Option::LongPressTime => config.gesture.long_press_time = parsed,
				}
			}
			FlagSpec::U32(opt) => {
				let parsed = parse_u32_flag(flag, next_val)?;
				match opt {
					U32Option::Vendor => config.display_vendor = parsed,
					U32Option::Model => config.display_model = parsed,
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

const fn slice_eq_at(hay: &[u8], start: usize, needle: &[u8]) -> bool {
	let mut pos = 0_usize;
	while pos < needle.len() {
		let Some(hay_idx) = start.checked_add(pos) else {
			return false;
		};
		#[expect(
			clippy::indexing_slicing,
			reason = "Caller verifies start + needle.len() <= hay.len() and pos < needle.len()"
		)]
		if hay[hay_idx] != needle[pos] {
			return false;
		}
		pos = pos.saturating_add(1_usize);
	}
	true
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
