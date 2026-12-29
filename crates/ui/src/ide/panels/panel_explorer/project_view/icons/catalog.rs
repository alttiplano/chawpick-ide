pub(super) type Entry = (&'static str, &'static str, [u16; 2]);

include!(concat!(env!("OUT_DIR"), "/explorer_icons.rs"));
