use config::{Config, ConfigError, Environment, File};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Settings {
    pub server:   ServerSettings,
    pub core:     CoreSettings,
    pub database: DatabaseSettings,
    pub wiki:     WikiSettings,
    pub logging:  LoggingSettings,
    /// Demo mode (env `KUBUNO_DEMO_MODE`, set by the core on a public demo):
    /// every user gets a small fictional wiki on first access.
    #[serde(default)]
    pub demo_mode: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServerSettings {
    pub host: String,
    pub port: u16,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CoreSettings {
    pub url:             String,
    pub internal_secret: String,
}

impl CoreSettings {
    /// The client of the `drive` module, which stores this module's page files.
    ///
    /// It is given the **core's** URL: every call goes to the core's IPC relay
    /// (`/internal/ipc/drive/...`), which authenticates this module's internal
    /// secret, swaps in `drive`'s own and forwards the request. Handing the client
    /// `drive`'s own URL sent every call to a route that does not exist there (404).
    pub fn files_client(&self) -> crate::files_client::FilesClient {
        crate::files_client::FilesClient::new(self.url.clone(), self.internal_secret.clone())
    }
}

/// The `[database]` section is owned by kubuno-db: which of its fields matter
/// depends on the engine the administrator chooses at run time, and the pool is
/// opened by `kubuno_db::connect`.
pub use kubuno_db::DbSettings as DatabaseSettings;

#[derive(Debug, Clone, Deserialize)]
pub struct WikiSettings {
    pub max_content_size:   u64,
    pub max_template_depth: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LoggingSettings {
    pub level:  String,
    pub format: LogFormat,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum LogFormat {
    Pretty,
    Json,
}

impl Settings {
    pub fn load() -> Result<Self, ConfigError> {
        let mut builder = Config::builder()
            .set_default("server.host", "127.0.0.1")?
            .set_default("server.port", 3120i64)?
            .set_default("core.url", "http://127.0.0.1:8080")?
            .set_default("core.internal_secret", "")?
            .set_default("database.max_connections", 10u64)?
            .set_default("database.min_connections", 1u64)?
            .set_default("database.connect_timeout", 10u64)?
            .set_default("database.run_migrations", true)?
            .set_default("database.engine", "postgres")?
            // SQLite only: where `<schema>.sqlite` lives.
            .set_default("database.path", "./data/db")?
            .set_default("wiki.max_content_size", 2_097_152u64)?
            .set_default("wiki.max_template_depth", 16u64)?
            .set_default("logging.level", "info")?
            .set_default("logging.format", "pretty")?
            .add_source(File::with_name("config").required(false))
            .add_source(File::with_name("/etc/kubuno/modules/wiki/config").required(false));

        // Variables injected by the core supervisor - highest priority.
        builder = builder
            .set_override_option("core.url",             std::env::var("KUBUNO_CORE_URL").ok())?
            .set_override_option("core.internal_secret", std::env::var("KUBUNO_INTERNAL_SECRET").ok())?
            .set_override_option("database.host",     std::env::var("KUBUNO_DB_HOST").ok())?
            .set_override_option("database.port",     std::env::var("KUBUNO_DB_PORT").ok()
                                                        .and_then(|v| v.parse::<u64>().ok().map(|n| n.to_string())))?
            .set_override_option("database.user",     std::env::var("KUBUNO_DB_USER").ok())?
            .set_override_option("database.password", std::env::var("KUBUNO_DB_PASSWORD").ok())?
            .set_override_option("database.database", std::env::var("KUBUNO_DB_NAME").ok())?
            .set_override_option("database.path",     std::env::var("KUBUNO_DB_PATH").ok())?
            .set_override_option("database.engine",   std::env::var("KUBUNO_DB_ENGINE").ok())?;

        // Module environment variables (KW__).
        builder = builder.add_source(
            Environment::with_prefix("KW")
                .separator("__")
                .try_parsing(true),
        );

        // Demo switch handed down by the core (1 / true / yes / on).
        if let Ok(v) = std::env::var("KUBUNO_DEMO_MODE") {
            let on = matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on");
            builder = builder.set_override("demo_mode", on)?;
        }

        builder.build()?.try_deserialize()
    }
}
