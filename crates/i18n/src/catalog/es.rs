use crate::Text;

// Use tú consistently across Spanish-speaking regions.
pub fn text(text: Text) -> &'static str {
    match text {
        Text::Minimize => "Minimizar",
        Text::Maximize => "Maximizar",
        Text::Restore => "Restaurar",
        Text::Close => "Cerrar",
        Text::ChooseYourTheme => "Elige tu tema",
        Text::SystemTheme => "Sistema",
        Text::DarkTheme => "Oscuro",
        Text::LightTheme => "Claro",
        Text::LanguageName => "Español",
        Text::ChooseYourLanguage => "Elige tu idioma",
        Text::ChooseYourVoice => "Elige tu voz",
        Text::Continue => "Continuar",
        Text::Back => "Atrás",
        Text::PauseAnimation => "Pausar la animación",
        Text::PlayAnimation => "Reproducir la animación",
        Text::MuteMusic => "Silenciar la música",
        Text::UnmuteMusic => "Activar la música",
        Text::TryAgain => "Reintentar",
        Text::SessionEnded => "Tu sesión terminó. Vuelve a iniciar sesión para continuar.",
        Text::CouldNotStartSignIn => "No se pudo comenzar el inicio de sesión: {error}",
        Text::WaitingForBrowser => "Inicia sesión en tu navegador",
        Text::FinishInBrowser => "Cuando termines, vuelve a {app}.",
        Text::SetupLanguage => "Idioma",
        Text::SetupTheme => "Tema",
        Text::SetupSession => "Sesión",
        Text::SessionPending => "Esperando sesión…",
        Text::SessionReady => "Iniciada",
        Text::SetupVoice => "Voz · {voice}",
        Text::VoiceReady => "Lista",
        Text::VoiceDownloading => "Descargando · {percent} %",
        Text::PreparingWorkspace => "Preparando tu espacio",
        Text::EditorWillOpen => "El editor se abrirá cuando la voz esté lista.",
        Text::SetupReady => "Todo listo",
        Text::OpeningEditor => "Abriendo el editor…",
        Text::Cancel => "Cancelar",
        Text::LinkCopied => "Enlace copiado. Ábrelo en tu navegador.",
        Text::SessionNotSaved => {
            "El llavero no pudo guardar esta sesión: tendrás que volver a iniciar sesión la próxima vez."
        }
        Text::StartHeadline => "Mejorando la\nexperiencia de desarrollo.",
        Text::OpensBrowser => "Abre el navegador para iniciar sesión",
        Text::GetStarted => "Empezar",
        Text::SignInTimedOut => "El navegador tardó demasiado en volver.",
        Text::SignInRejected => "El código de inicio de sesión caducó o ya se usó.",
        Text::WebsiteUnavailable => "El sitio web está ocupado o caído en este momento.",
        Text::WebsiteUnreachable => "No se pudo conectar con el sitio web. Revisa tu conexión.",
        Text::WebsiteUnexpected => "El sitio web envió una respuesta que esta versión no entiende.",
        Text::CheckForUpdates => "Buscar actualizaciones",
        Text::SignOut => "Cerrar sesión",
        Text::ViewProfile => "Ver perfil",
        Text::Offline => "Sin conexión",
        Text::OfflineDetail => {
            "No se pudo conectar con el sitio web. Tu sesión se conserva y se reintenta en segundo plano."
        }
        Text::UpdateTitle => "Actualizar {app}",
        Text::WhatsNew => "Novedades",
        Text::UpdateAndRestart => "Actualizar y reiniciar",
        Text::Later => "Más tarde",
    }
}
