use crate::Text;

// Use tú consistently across Spanish-speaking regions.
pub(super) fn text(text: Text) -> &'static str {
    match text {
        Text::Minimize => "Minimizar",
        Text::Maximize => "Maximizar",
        Text::Restore => "Restaurar",
        Text::Close => "Cerrar",
        Text::CodeMode => "CODE",
        Text::ZenMode => "ZEN",
        Text::HideLeftPanel => "Ocultar panel izquierdo",
        Text::ShowLeftPanel => "Mostrar panel izquierdo",
        Text::BottomPanel => "Panel inferior",
        Text::HideBottomPanel => "Ocultar panel inferior",
        Text::ShowBottomPanel => "Mostrar panel inferior",
        Text::HideRightPanel => "Ocultar panel derecho",
        Text::ShowRightPanel => "Mostrar panel derecho",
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
        Text::VoiceFailed => "No se pudo instalar la voz",
        Text::VoiceUnsupported => "Voz no disponible en este sistema",
        Text::VoiceStorage => "Revisa el espacio y los permisos",
        Text::VoiceInvalid => "No se pudo verificar la voz",
        Text::VoiceNetwork => "Revisa tu conexión a Internet",
        Text::VoiceDownloading => "Descargando · {percent} %",
        Text::PreparingWorkspace => "Preparando tu espacio",
        Text::EditorWillOpen => "El editor se abrirá cuando la voz esté lista.",
        Text::SetupReady => "Todo listo",
        Text::OpeningEditor => "Abriendo el editor…",
        Text::Cancel => "Cancelar",
        Text::ReopenBrowser => "Abrir navegador",
        Text::OpeningBrowser => "Abriendo navegador…",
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
        Text::Settings => "Configuración",
        Text::QuickMenu => "Menú rápido",
        Text::Appearance => "Apariencia",
        Text::AccentColor => "Color de acento",
        Text::AccentBlue => "Azul",
        Text::AccentOrange => "Naranja",
        Text::AccentGreen => "Verde",
        Text::LanguageAndVoice => "Idioma y voz",
        Text::Voice => "Voz",
        Text::VoiceNone => "Ninguna",
        Text::VoiceLoading => "Cargando voces…",
        Text::VoiceEmpty => "Sin voces instaladas",
        Text::VoiceReadError => "Error al listar las voces",
        Text::AboutApp => "Acerca de {app}",
        Text::AboutVersion => "Versión {version}",
        Text::TechnicalDetails => "Información técnica",
        Text::AboutSystem => "Sistema operativo",
        Text::AboutArchitecture => "Arquitectura",
        Text::CopyDetails => "Copiar",
        Text::DetailsCopied => "Copiado",
        Text::AboutOk => "Aceptar",
        Text::CheckForUpdates => "Buscar actualizaciones",
        Text::LoginEmail => "Correo",
        Text::SignOut => "Cerrar sesión",
        Text::ViewProfile => "Ver perfil",
        Text::Offline => "Sin conexión",
        Text::OfflineDetail => {
            "No se pudo conectar con el sitio web. Tu sesión se conserva y se reintenta en segundo plano."
        }
        Text::WhatsNew => "Novedades",
        Text::UpdateAndRestart => "Actualizar y reiniciar",
        Text::Update => "Actualizar",
        Text::Updating => "Actualizando…",
        Text::UpdateUnconfigured => "Las actualizaciones oficiales aún no están habilitadas.",
        Text::UpdateUnsupported => "Esta instalación no admite actualizaciones automáticas.",
        Text::DownloadAppImage => "Descargar AppImage",
        Text::AppImageLocation => {
            "El IDE no pudo identificar un archivo AppImage único para reemplazarlo de forma segura."
        }
        Text::AppImagePermissions => {
            "Para actualizar automáticamente, la AppImage y su carpeta deben ser tuyas y solo tú debes poder modificarlas."
        }
        Text::AppImageMount => {
            "El IDE no pudo verificar el montaje FUSE de esta AppImage. Abre el archivo original sin extraerlo o descarga la nueva versión."
        }
        Text::AppImageFilesystem => "La ubicación de la AppImage es de solo lectura o impide ejecutar archivos.",
        Text::AppImageSpace => {
            "Falta espacio junto a la AppImage. Libera espacio o descarga la nueva versión en otra ubicación."
        }
        Text::AppImageExchange => "El sistema de archivos no permitió reemplazar la AppImage de forma segura.",
        Text::UpdateInvalid => "No se pudo verificar la actualización. Inténtalo más tarde.",
        Text::UpdateStorage => "No se pudo guardar la actualización. Revisa el espacio disponible.",
        Text::UpdateConfirmed => "Actualizado a la versión {version}",
        Text::UpdateRestored => "Se restauró la versión anterior.",
        Text::UpdateLocked => "Otra ventana está actualizando el IDE. Inténtalo más tarde.",
        Text::UpdateRecovery => "No se pudo confirmar la instalación. Revisa la versión instalada antes de reiniciar.",
        Text::UpdateUnconfirmed => {
            "No se pudo confirmar el reinicio. Comprueba si se abrió otra ventana antes de cerrar esta."
        }
        Text::UpdatePreview => "Simulación · Sin cambios en tu equipo",
        Text::UpdateChecking => "Buscando actualizaciones…",
        Text::UpdateCurrent => "Ya tienes la última versión.",
        Text::UpdateOffline => "No se pudo buscar la actualización. Revisa tu conexión.",
        Text::UpdateNotes => {
            "Prueba el nuevo botón de actualización, el progreso de descarga y las opciones de reinicio."
        }
        Text::UpdateDownload => "Descargando · {percent}%",
        Text::UpdateFailed => "Se interrumpió la descarga. Inténtalo de nuevo.",
        Text::UpdateVerify => "Verificando actualización…",
        Text::UpdateAuthorize => "Linux pedirá permiso para instalar el paquete .deb.",
        Text::DebAuthorize => "Autorizar instalación",
        Text::DebDenied => "Autorización no disponible o denegada. Revisa el agente de autenticación de Linux.",
        Text::DebLocked => "El gestor de paquetes está ocupado. Espera a que termine y vuelve a intentarlo.",
        Text::DebDependencies => "Revisa las dependencias en el gestor de paquetes antes de reintentar.",
        Text::DebRepair => {
            "No se pudo confirmar la instalación. Revisa Chawpick IDE en el gestor de paquetes antes de reiniciar."
        }
        Text::UpdateAllow => "Simular autorización",
        Text::UpdateInstall => "Instalando actualización…",
        Text::UpdateUnsaved => {
            "No se pudieron guardar las preferencias. El reinicio se pausó para conservar tus cambios."
        }
        Text::UpdateBusy => "Hay una tarea en curso. Reinicia cuando termine.",
        Text::UpdateReady => "Actualización lista. Reinicia cuando quieras.",
        Text::RestartLater => "Reiniciar más tarde",
        Text::Restart => "Reiniciar",
        Text::UpdateRestarting => "Reiniciando…",
        Text::UpdateSuccess => "Simulación completada · {version}",
        Text::Later => "Más tarde",
    }
}
