//! Les mots des listes fermées. Un mot écrit ne change plus jamais de sens.

use crate::RouteShape;
use kyf_model::{
    CableShape, DeviceSize, LineStyle, Medium, PortKind, PortMode, PortNature, PortRole, VlanLabels,
};

/// Une valeur d'une liste fermée.
pub trait Word: Copy {
    /// Son mot.
    fn text(self) -> &'static str;
    /// La valeur de ce mot ; `None` s'il est inconnu.
    fn find(text: &str) -> Option<Self>;
}

macro_rules! words {
    ($type:ident { $($value:ident = $text:literal),* $(,)? }) => {
        impl Word for $type {
            fn text(self) -> &'static str {
                match self {
                    $(Self::$value => $text,)*
                }
            }

            fn find(text: &str) -> Option<Self> {
                match text {
                    $($text => Some(Self::$value),)*
                    _ => None,
                }
            }
        }
    };
}

words!(DeviceSize { Small = "small", Normal = "normal", Large = "large" });
words!(Medium {
    Copper = "copper",
    SingleModeFiber = "singleModeFiber",
    MultiModeFiber = "multiModeFiber",
    Dac = "dac",
    Aoc = "aoc",
    Radio = "radio",
    Cellular = "cellular",
    FibreChannel = "fibreChannel",
    Usb = "usb",
    Console = "console",
    Virtual = "virtual",
    Wan = "wan",
    HighAvailability = "highAvailability",
    Custom = "custom",
});
words!(LineStyle { Dashed = "dashed", Dotted = "dotted" });
words!(CableShape { Straight = "straight", Angled = "angled", Curved = "curved" });
words!(PortKind {
    Copper = "copper",
    Fiber = "fiber",
    Radio = "radio",
    Virtual = "virtual",
    Console = "console",
    Storage = "storage",
    Usb = "usb",
    Other = "other",
});
words!(PortNature {
    Physical = "physical",
    SubInterface = "subInterface",
    Vlan = "vlan",
    Virtual = "virtual",
    Loopback = "loopback",
});
words!(PortRole {
    Access = "access",
    Uplink = "uplink",
    Management = "management",
    Wan = "wan",
    Lan = "lan",
    Storage = "storage",
    Console = "console",
});
words!(PortMode { Access = "access", Trunk = "trunk", Hybrid = "hybrid" });
words!(VlanLabels { Hidden = "hidden", Modes = "modes", All = "all" });
words!(RouteShape {
    VerticalZ = "verticalZ",
    HorizontalZ = "horizontalZ",
    VerticalL = "verticalL",
    HorizontalL = "horizontalL",
});
