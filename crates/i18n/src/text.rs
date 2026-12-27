macro_rules! texts {
    ($($(#[$attribute:meta])* $key:ident,)*) => {
        /// Stable message keys shared by all language catalogs.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Text {
            $($(#[$attribute])* $key,)*
        }

        impl Text {
            pub const ALL: &[Self] = &[$(Self::$key,)*];
        }
    };
}

texts! {
    // Window controls
    Minimize,
    Maximize,
    Restore,
    Close,

    // Workspace modes and panels
    CodeMode,
    ZenMode,
    HideLeftPanel,
    ShowLeftPanel,
    BottomPanel,
    HideBottomPanel,
    ShowBottomPanel,
    HideRightPanel,
    PanelTooltip,
    ShowRightPanel,

    // Radar
    Radar,
    RadarPinned,
    RadarSystem,
    RadarCpu,
    RadarRam,
    RadarGraphics,
    RadarTemperature,
    RadarDisk,
    RadarNetwork,
    RadarBattery,
    RadarFree,
    RadarRate,
    RadarPin,
    RadarUnpin,
    RadarOptions,
    RadarDisplay,
    RadarInterval,
    RadarSeconds,
    RadarCharts,
    RadarClear,
    RadarReset,
    RadarLoading,
    RadarUnavailable,
    RadarFailed,

    // Onboarding
    ChooseYourLanguage,
    ChooseYourVoice,
    ChooseYourTheme,
    SystemTheme,
    DarkTheme,
    LightTheme,
    LanguageName,
    Continue,
    Back,
    PauseAnimation,
    PlayAnimation,
    MuteMusic,
    UnmuteMusic,

    // Sign-in
    TryAgain,
    SessionEnded,
    RestoringSession,
    LoadingProfile,
    ProfileFailed,
    TemporaryProfile,
    KeychainUnavailable,
    RestoreFailed,
    SigningOut,
    SignOutFailed,
    /// `{error}` contains the operating system's message.
    CouldNotStartSignIn,
    WaitingForBrowser,
    FinishInBrowser,
    SetupLanguage,
    SetupTheme,
    SetupSession,
    SessionPending,
    SessionReady,
    SetupVoice,
    VoiceReady,
    VoiceDownloading,
    WithoutVoice,
    SavingLocal,
    InstallVoice,
    VoiceFailed,
    VoiceUnsupported,
    VoiceStorage,
    VoiceInvalid,
    VoiceNetwork,
    PreparingWorkspace,
    EditorWillOpen,
    SetupReady,
    OpeningEditor,
    Cancel,
    ReopenBrowser,
    OpeningBrowser,
    LinkCopied,
    SessionNotSaved,
    StartHeadline,
    GetStarted,
    OpensBrowser,

    // Sign-in errors
    SignInTimedOut,
    SignInRejected,
    WebsiteUnavailable,
    WebsiteUnreachable,
    WebsiteUnexpected,

    // Status bar and account menu
    Settings,
    QuickMenu,
    MenuAppearance,
    Appearance,
    AccentColor,
    AccentBlue,
    AccentOrange,
    AccentGreen,
    LanguageAndVoice,
    Voice,
    VoiceNone,
    VoiceLoading,
    VoiceEmpty,
    VoiceReadError,
    AboutApp,
    AboutVersion,
    TechnicalDetails,
    AboutSystem,
    AboutArchitecture,
    CopyDetails,
    DetailsCopied,
    AboutOk,
    CheckForUpdates,
    LoginEmail,
    SignOut,
    ViewProfile,
    Notifications,
    NoNotifications,
    NoInternet,
    BackOnline,
    AccountReconnecting,
    VoiceDownloadingStart,
    VoiceDownloadingNotice,
    VoiceDownloadFailed,
    VoiceInstalledNotice,
    SaveChangesFailed,
    DismissNotification,
    Offline,
    OfflineDetail,

    // Mini Apps
    MiniApps,
    MiniAppsAll,
    MiniAppsPinned,
    MiniAppsRecent,
    MiniAppsPin,
    MiniAppsUnpin,
    MiniAppsEscape,
    PhotoPick,
    CompareCode,
    CordPick,
    ShareCode,

    // Settings
    SearchSettings,
    DocsAndTutorials,
    SearchShortcuts,
    SearchAgents,
    NoSettings,
    Shortcuts,
    Agents,
    GlobalKeys,
    ApplyToAllAgents,
    AgentShortcutSlot,
    ShortcutModes,
    ShortcutPanels,
    ShortcutWheels,
    SwitchCode,
    SwitchZen,
    ToggleLeft,
    ToggleBottom,
    ToggleRight,
    ToggleStartMenu,
    ResetKeys,
    ResetShortcut,
    Wheel,
    Wheels,
    WheelKey,
    AddWheel,
    RemoveWheel,
    ResetWheel,
    RenameWheel,
    WheelName,
    WheelActions,
    WheelIde,
    WheelTerminal,
    WheelGit,
    WheelLeftHint,
    WheelBottomHint,
    WheelRightHint,
    WheelSettingsHint,
    WheelShortcutsLabel,
    WheelEditorLabel,
    WheelAudioLabel,
    WheelKeysHint,
    WheelAppearanceHint,
    WheelEditHint,
    WheelAudioHint,
    WheelChatHint,
    WheelPetHint,
    WheelGeneralHint,
    WheelAccountHint,
    WheelCargoHint,
    WheelBunHint,
    WheelCommitHint,
    WheelPullHint,
    WheelPushHint,
    WheelEmptySlot,
    MoveWheelLeft,
    MoveWheelRight,
    ActionUnavailable,
    WheelUnavailable,
    Unassigned,
    ClearSlot,
    LeftPanel,
    RightPanel,
    Companion,
    Gallery,
    Customize,
    Behavior,
    NoPet,
    PetName,
    PetReact,
    Typography,
    FontDefault,
    FontMono,
    FontSample,
    FontInterface,
    FontCode,
    FontFamily,
    FontWeight,
    FontSize,
    FontRegular,
    FontMedium,
    FontSemiBold,
    FontBold,
    FontDecrease,
    FontIncrease,
    FontReset,
    FontSentence,
    Motion,
    ReduceMotion,
    Audio,
    Music,
    MusicIntro,
    Effects,
    EffectsLanguage,
    Chat,
    SendMessage,
    ChatNewline,
    ChatPreview,
    ChatShortcutHint,
    General,
    Startup,
    StartBottom,
    Updates,
    Account,
    Profile,
    ConfirmSignOut,
    SaveError,

    // Update dialog
    /// `{app}` is the display name.
    WhatsNew,
    UpdateAndRestart,
    Update,
    Updating,
    UpdatePreview,
    UpdateUnconfigured,
    UpdateUnsupported,
    DownloadAppImage,
    AppImageLocation,
    AppImagePermissions,
    AppImageMount,
    AppImageFilesystem,
    AppImageSpace,
    AppImageExchange,
    UpdateInvalid,
    UpdateStorage,
    UpdateConfirmed,
    UpdateRestored,
    UpdateLocked,
    UpdateRecovery,
    UpdateUnconfirmed,
    UpdateChecking,
    UpdateCurrent,
    UpdateOffline,
    UpdateNotes,
    UpdateDownload,
    UpdateFailed,
    UpdateVerify,
    UpdateAuthorize,
    UpdateAllow,
    DebAuthorize,
    DebDenied,
    DebLocked,
    DebDependencies,
    DebRepair,
    UpdateInstall,
    UpdateBusy,
    UpdateUnsaved,
    UpdateReady,
    RestartLater,
    Restart,
    UpdateRestarting,
    UpdateSuccess,
    Later,
}

// Preserve unknown placeholders and never expand braces inside replacement values.
pub(super) fn fill(template: &str, values: &[(&str, &str)]) -> String {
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
