//! What the app says, in each language it speaks: English, Spanish and Simplified Chinese.
//! The messages are compiled in, so they work offline. Nothing here draws: the UI asks a
//! [`Language`] for a [`Text`] and draws the message.

mod catalog;
mod language;
mod text;

pub use language::Language;
pub use text::Text;
