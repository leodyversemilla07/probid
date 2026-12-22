use std::path::PathBuf;

use laravel::config::database::{ConnectionConfig, Database};
use laravel::config::{self, Env, Section};

#[derive(Clone, Section)]
pub(crate) struct Refresh {
    #[env("PROBID_ALLOW_REFRESH", default = false)]
    enabled: bool,
    #[env("DATABASE_URL")]
    url: Option<String>,
    #[env("DB_WRITE_URL")]
    write_override: Option<String>,
    #[env("DB_READ_HOSTS")]
    read_override: Option<String>,
}

impl Refresh {
    pub fn allowed(&self) -> bool {
        // Never write through the fallback cache connection or a separate write endpoint.
        self.enabled
            && self.write_override.is_none()
            && self.read_override.is_none()
            && self.url.as_deref().is_some_and(|url| {
                url == "sqlite::memory:"
                    || (url.starts_with("sqlite://")
                        && (url.ends_with(".sqlite?mode=rw") || url.ends_with(".sqlite?mode=rwc")))
            })
    }
}

#[config::section]
fn database(env: &Env) -> Database {
    let mut database = Database {
        default: "sqlite".into(),
        ..Default::default()
    };

    database
        .add_connection("sqlite", ConnectionConfig::new(cache_url(env)))
        .apply_env(env);

    database
}

fn cache_url(env: &Env) -> String {
    let file = env
        .get::<String>("PROBID_CACHE_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".probid")))
        .map(|dir| dir.join("probid.db"));

    // Never create or migrate an existing cache just to check its status.
    match file {
        Some(path) if path.is_file() => {
            let path = path.to_string_lossy().replace('%', "%25").replace('?', "%3F");
            format!("sqlite://{path}?mode=ro")
        }
        _ => "sqlite::memory:".into(),
    }
}
