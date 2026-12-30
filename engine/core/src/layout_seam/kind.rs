//! Box layout kinds and schema-derived default control sizes.
use crate::style_ir::named;

/// Fixed intrinsic size of a native control button in 1/64 px units.
pub const fn native_button_size() -> [i32; 2] {
    named::BUTTON_SIZE
}

/// Qualified `buttonStyles` ordinals for LLP 1258.004. An omitted style uses plain.
pub const fn measured_button_ordinal(style: u32) -> Option<u32> {
    match style {
        0 => Some(1),
        1..=12 => Some(style),
        _ => None,
    }
}

/// Style zero is a form control. A date uses its language length (at most eleven)
/// in the low byte. The other controls leave those values free.
pub const CHECKBOX_FACE: u8 = 64;
pub const SELECT_FACE: u8 = 128;
pub const SELECT_RTL_FACE: u8 = 192;

/// The size word shared by the receipt key and the platform callback. The low byte is
/// the control size. A zero limit follows the reader, otherwise it indexes textStyleBodies.
pub const fn measured_button_size(control: u8, limit: u8) -> u32 {
    // UIKit shares one capture for large and extra-large.
    let control = if control == 5 { 4 } else { control };
    control as u32 | ((limit as u32) << 8)
}

macro_rules! layout_kinds {
    (
        $( $(#[$doc:meta])* $kind:ident, )*
        @controls { $( $(#[$control_doc:meta])* $control:ident => $size:literal, )* }
    ) => {
        /// Fixed default intrinsic size of a form control leaf in 1/64 px units.
        pub const fn form_control_size(kind: LayoutKind) -> Option<[i32; 2]> {
            match kind.control_kind() {
                $(LayoutKind::$control => Some(named::CONTROL_SIZES[$size]),)*
                _ => None,
            }
        }

        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u32)]
        pub enum LayoutKind {
            $( $(#[$doc])* $kind, )*
            $( $(#[$control_doc])* $control, )*
            /// Internal measurement wrapper. Only the authored row establishes a height.
            VirtualRow,
            /// A popover that scrolls: a `Popover` for its place and size, a `Scroll` for its content.
            ScrollPopover,
            /// A wheel or a page of choices uses the ordinary select metrics beside a pop-up.
            #[cfg(exact_button_metrics)]
            SelectList,
        }

        impl LayoutKind {
            /// Every kind a plan or a wire can mount, in wire order.
            pub const ALL: [Self; 40 + cfg!(exact_button_metrics) as usize] = [
                $(Self::$kind,)* $(Self::$control,)* Self::VirtualRow, Self::ScrollPopover,
                #[cfg(exact_button_metrics)]
                Self::SelectList,
            ];

            pub const fn control_kind(self) -> Self {
                #[cfg(exact_button_metrics)]
                if let Self::SelectList = self {
                    return Self::Select;
                }
                self
            }

            pub fn is_form_control(self) -> bool {
                matches!(self.control_kind(), $(Self::$control)|*)
            }

            pub fn is_select(self) -> bool {
                self.control_kind() == Self::Select
            }

            pub fn is_top_layer(self) -> bool {
                matches!(self, Self::Dialog | Self::Popover | Self::ScrollPopover)
            }

            /// Whether a host scrolls this box. A clipped box has scroll bounds too, but nothing
            /// moves it.
            pub fn is_scroll(self) -> bool {
                matches!(self, Self::Scroll | Self::ScrollPopover)
            }

            pub fn is_text(self) -> bool {
                matches!(
                    self,
                    Self::Text | Self::Field | Self::AbsentText | Self::TextArea
                )
            }

            /// Whether this box participates in HTML table formation.
            pub fn is_table_part(self) -> bool {
                matches!(
                    self,
                    Self::Table
                        | Self::TableCaption
                        | Self::TableHead
                        | Self::TableBody
                        | Self::TableFoot
                        | Self::TableRow
                        | Self::TableCell
                )
            }

            /// Whether boxes of this kind cannot hold general layout children.
            pub fn is_leaf(self) -> bool {
                self.is_text()
                    || self.is_form_control()
                    || matches!(
                        self,
                        Self::Progress
                            | Self::ProgressBar
                            | Self::Image
                            | Self::WebView
                            | Self::Video
                            | Self::NativeView
                    )
            }

            /// Whether this box holds children that layout ignores like captions: the options
            /// of a `Select`, or the files of a `Video`.
            pub fn holds_unlaid(self) -> bool {
                self.is_select() || self == Self::Video
            }

            /// Whether `self` can hold `child` in the layout tree: any non-leaf container,
            /// one that holds children without a box, or
            /// a `Text`/`AbsentText` paragraph holding nested inline `Text`/`AbsentText` runs,
            /// and an image where the paragraph keeps room for one.
            pub fn accepts_child(self, child: Self) -> bool {
                !self.is_leaf()
                    || (cfg!(exact_native_slots) && self == Self::NativeView)
                    || self.holds_unlaid()
                    || (matches!(self, Self::Text | Self::AbsentText)
                        && (matches!(child, Self::Text | Self::AbsentText)
                            || cfg!(exact_run_room) && child == Self::Image))
            }

            pub(crate) fn wire(n: u32) -> Option<Self> {
                Self::ALL.get(n as usize).copied()
            }
        }
    };
}

layout_kinds! {
    Container,
    Text,
    Field,
    Button,
    AbsentText,
    TextArea,
    Scroll,
    /// CSS button container (Pressable without href), laid out via `ButtonFrame`.
    ButtonBox,
    /// Indeterminate progress control (`type="progress"` without value/start): 20×20 points.
    Progress,
    /// Determinate progress bar (`type="progress"` with value/start): 10em×1em, border-box.
    ProgressBar,
    /// A native metadata record that has no box in the layout.
    Metadata,
    /// A pressable carrying an `href` destination: lays out as a container, distinct from
    /// `Container` so clearing `href` restores `ButtonBox` only on pressables.
    Link,
    /// A replaced image box whose natural size and ratio enter layout when known.
    Image,
    /// A native modal dialog laid out out-of-flow in its own viewport containing block.
    Dialog,
    /// A replaced SVG viewport whose child vector shapes do not enter box layout.
    Svg,
    /// HTML table parts (`table`, `caption`, `thead`, `tbody`, `tfoot`, `tr`, `th`/`td`).
    Table,
    TableCaption,
    TableHead,
    TableBody,
    TableFoot,
    TableRow,
    TableCell,
    /// A top-layer popover laid out out-of-flow in its own viewport containing block (`fit-content`).
    Popover,
    WebView,
    Canvas,
    /// A replaced video box (`<video>`) with HTML default object size 300×150.
    Video,
    /// An app-owned or package-owned native view leaf (`LLP 1024`).
    NativeView,
    @controls {
        /// Native form control leaves sized from schema control metrics (`LLP 1069.001`).
        Checkbox => 0,
        Switch => 1,
        Select => 2,
        Range => 3,
        File => 4,
        Date => 5,
        Time => 6,
        DateTimeLocal => 7,
        Stepper => 8,
        Color => 9,
        /// The calendar of a date input with `multiple`, where a host measures the button of one day.
        Dates => 5,
    }
}
