//! English, the reference: the other catalogs keep its named values, such as `{username}`.

use crate::Text;

pub fn text(text: Text) -> &'static str {
    match text {
        Text::Minimize => "Minimize",
        Text::Maximize => "Maximize",
        Text::Restore => "Restore",
        Text::Close => "Close",
        Text::ChooseYourLanguage => "Choose your language",
        Text::Continue => "Continue",
        Text::SignIn => "Sign in",
        Text::TryAgain => "Try again",
        Text::SessionEnded => "Your session ended. Sign in again to continue.",
        Text::CouldNotStartSignIn => "Couldn't start signing in: {error}",
        Text::WaitingForBrowser => "Waiting for the browser…",
        Text::FinishInBrowser => "Finish signing in on the page that opened, then come back here.",
        Text::Cancel => "Cancel",
        Text::CopyLink => "Copy link",
        Text::LinkCopied => "Link copied. Open it in the browser you sign in with.",
        Text::Welcome => "Welcome, @{username}",
        Text::SessionNotSaved => "The keychain couldn't keep this session: you'll sign in again next time.",
        Text::GetStarted => "Get started",
        Text::SignInTimedOut => "The browser took too long to come back.",
        Text::SignInRejected => "The sign-in code expired or was already used.",
        Text::WebsiteUnavailable => "The website is busy or down right now.",
        Text::WebsiteUnreachable => "Couldn't reach the website. Check your connection.",
        Text::WebsiteUnexpected => "The website sent an answer this version doesn't understand.",
        Text::CheckForUpdates => "Check for updates",
        Text::SignOut => "Sign out",
        Text::ViewProfile => "View profile",
        Text::Offline => "Offline",
        Text::OfflineDetail => "Couldn't reach the website. Your session is kept and retried in the background.",
        Text::UpdateTitle => "Update {app}",
        Text::WhatsNew => "What's new",
        Text::UpdateAndRestart => "Update and restart",
        Text::Later => "Later",
    }
}
