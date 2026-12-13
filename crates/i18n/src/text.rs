//! Every message the app shows, by stable key, and how named values fill them in.

/// Declares [`Text`] and [`Text::ALL`] from one list, so no key can be left out of either.
macro_rules! texts {
    ($($(#[$attribute:meta])* $key:ident,)*) => {
        /// A message the app shows. Every catalog has it in its language.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Text {
            $($(#[$attribute])* $key,)*
        }

        impl Text {
            /// Every key, for checks that go through them all.
            pub const ALL: &[Self] = &[$(Self::$key,)*];
        }
    };
}

texts! {
    // The window's own title bar
    Minimize,
    Maximize,
    Restore,
    Close,
    // Onboarding
    ChooseYourLanguage,
    Continue,
    // Signing in
    SignIn,
    TryAgain,
    SessionEnded,
    /// Named value: `{error}`, the system's reason.
    CouldNotStartSignIn,
    WaitingForBrowser,
    FinishInBrowser,
    Cancel,
    CopyLink,
    LinkCopied,
    /// Named value: `{username}`, without the `@`.
    Welcome,
    SessionNotSaved,
    GetStarted,
    // Why signing in failed
    SignInTimedOut,
    SignInRejected,
    WebsiteUnavailable,
    WebsiteUnreachable,
    WebsiteUnexpected,
    // Status bar
    CheckForUpdates,
    SignOut,
    ViewProfile,
    Offline,
    OfflineDetail,
    // Update dialog
    /// Named value: `{app}`, the app's name.
    UpdateTitle,
    WhatsNew,
    UpdateAndRestart,
    Later,
}

/// `template` with each `{name}` replaced by its value. Braces around any other name stay as they
/// are, and a value is never filled in again.
pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut filled = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        filled.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let named = after.split_once('}').and_then(|(name, tail)| {
            let (_, value) = values.iter().find(|(known, _)| *known == name)?;
            Some((*value, tail))
        });
        match named {
            Some((value, tail)) => {
                filled.push_str(value);
                rest = tail;
            }
            None => {
                filled.push('{');
                rest = after;
            }
        }
    }
    filled.push_str(rest);
    filled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_values_go_wherever_the_message_puts_them() {
        assert_eq!(fill("Welcome, @{username}", &[("username", "ana")]), "Welcome, @ana");
        assert_eq!(fill("{b} y {a}", &[("a", "1"), ("b", "2")]), "2 y 1");
    }

    #[test]
    fn unknown_names_and_stray_braces_stay() {
        assert_eq!(fill("{missing} { }", &[]), "{missing} { }");
        assert_eq!(fill("{a}", &[("a", "{a}")]), "{a}");
    }
}
