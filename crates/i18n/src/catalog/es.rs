use crate::Text;

// Use tú consistently across Spanish-speaking regions.
pub fn text(text: Text) -> &'static str {
    match text {
        Text::Minimize => "Minimizar",
        Text::Maximize => "Maximizar",
        Text::Restore => "Restaurar",
        Text::Close => "Cerrar",
        Text::LanguageName => "Español",
        Text::ChooseYourLanguage => "Elige tu idioma",
        Text::ChooseYourVoice => "Elige tu voz",
        Text::Continue => "Continuar",
        Text::Back => "Atrás",
        Text::PauseAnimation => "Pausar la animación",
        Text::PlayAnimation => "Reproducir la animación",
        Text::MuteMusic => "Silenciar la música",
        Text::UnmuteMusic => "Activar la música",
        Text::ListenToVoice => "Escuchar a {voice}",
        Text::StopVoice => "Detener a {voice}",
        Text::AccentSpain => "España",
        Text::AccentColombia => "Colombia",
        Text::AccentMexico => "México",
        Text::AccentPeru => "Perú",
        Text::AccentUnitedStates => "Estados Unidos",
        Text::AccentUnitedKingdom => "Reino Unido",
        Text::AccentIreland => "Irlanda",
        Text::AccentMandarin => "Mandarín",
        Text::AccentShaanxi => "Shaanxi",
        Text::SignIn => "Iniciar sesión",
        Text::TryAgain => "Reintentar",
        Text::SessionEnded => "Tu sesión terminó. Vuelve a iniciar sesión para continuar.",
        Text::CouldNotStartSignIn => "No se pudo comenzar el inicio de sesión: {error}",
        Text::WaitingForBrowser => "Esperando al navegador…",
        Text::FinishInBrowser => "Termina de iniciar sesión en la página que se abrió y vuelve aquí.",
        Text::Cancel => "Cancelar",
        Text::CopyLink => "Copiar enlace",
        Text::LinkCopied => "Enlace copiado. Ábrelo en el navegador con el que inicias sesión.",
        Text::Welcome => "Te damos la bienvenida, @{username}",
        Text::SessionNotSaved => {
            "El llavero no pudo guardar esta sesión: tendrás que volver a iniciar sesión la próxima vez."
        }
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
