pub(super) type Entry = (&'static str, &'static str, [u16; 2]);

include!(concat!(env!("OUT_DIR"), "/filesystem_icons.rs"));
