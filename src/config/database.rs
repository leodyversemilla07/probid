use std::path::PathBuf;

use laravel::config::database::{ConnectionConfig, Database};
use laravel::config::{self, Env};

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

    // Never create or migrate the Python cache just to check its status.
    match file {
        Some(path) if path.is_file() => {
            let path = path.to_string_lossy().replace('%', "%25").replace('?', "%3F");
            format!("sqlite://{path}?mode=ro")
        }
        _ => "sqlite::memory:".into(),
    }
}
