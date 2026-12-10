//! Application errors. They are `Clone` because they travel inside the frontends' messages, and the
//! messages never contain signed URLs, tokens or storage paths.

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AppError {
    #[error("Server non raggiungibile. Controlla la connessione.")]
    Network,
    #[error("Il server non ha risposto in tempo.")]
    Timeout,
    #[error("{message}")]
    Api { status: u16, code: String, message: String },
    #[error("Il collegamento al file è scaduto.")]
    UrlExpired,
    /// A chosen playlist image over the upload limit (checked before sending).
    #[error("L'immagine pesa troppo: il limite è 10 MB.")]
    ImageTooLarge,
    /// A chosen file that is empty or not an image (checked before sending).
    #[error("Questo file non è un'immagine che Psytify sa leggere. Scegli un PNG, JPG, WebP, GIF o BMP.")]
    ImageNotSupported,
    /// The system's file picker would not open (no portal on this desktop).
    #[error("Non riesco ad aprire la scelta del file su questo desktop.")]
    FilePickerUnavailable,
    /// The chosen file could not be opened or read.
    #[error("Non riesco a leggere questo file.")]
    FileUnreadable,
    /// A playlist image needs the account: the server keeps it.
    #[error("Accedi per usare un'immagine personalizzata.")]
    SignInRequired,
    #[error("Il server ha inviato una risposta non valida.")]
    InvalidResponse,
    #[error("Indirizzo del server non valido: {0}")]
    InvalidBaseUrl(String),
    #[error("Nessuna uscita audio disponibile.")]
    AudioDevice,
    #[error("Il file audio non è riproducibile.")]
    AudioDecode,
    #[error("Impossibile spostarsi in questo punto del brano.")]
    Seek,
    #[error("Impossibile scrivere {0}.")]
    Io(String),
    /// A job cancelled by whoever asked for it (a download removed from the queue).
    #[error("Operazione annullata.")]
    Cancelled,
    #[error("Accesso non riuscito. Riprova.")]
    AuthFailed,
    /// An error explained by Clerk (wrong password, expired code...), already in Italian.
    #[error("{0}")]
    Auth(String),
    #[error("Accesso annullato.")]
    AuthCancelled,
    #[error("La sessione è scaduta: accedi di nuovo.")]
    AuthExpired,
    #[error("La porta {0} è occupata: chiudi l'altro programma o cambia oauth_port.")]
    AuthPortBusy(u16),
    #[error("Il login non è configurato: imposta clerk_issuer.")]
    AuthNotConfigured,
    #[cfg(feature = "video")]
    #[error("Videoclip non disponibile.")]
    Video,
}

impl AppError {
    /// The server no longer knows the requested content (`404`).
    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::Api { status: 404, .. })
    }

    /// Translates a reqwest error without keeping its text, which can contain the URL.
    pub fn from_http(err: &reqwest::Error) -> Self {
        if err.is_timeout() {
            Self::Timeout
        } else if err.is_decode() {
            Self::InvalidResponse
        } else {
            Self::Network
        }
    }
}
