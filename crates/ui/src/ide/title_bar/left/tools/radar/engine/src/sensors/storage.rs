use crate::{Reading, platform};

pub(super) fn read() -> Option<Reading> {
    platform::free_space().map(Reading::Bytes)
}
