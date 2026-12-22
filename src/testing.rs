use laravel::Application;
use laravel::foundation::ApplicationBuilder;

pub fn create() -> Application {
    configure().create()
}

pub fn configure() -> ApplicationBuilder {
    crate::configure().for_testing(env!("CARGO_MANIFEST_DIR")).with_envs([
        ("APP_ENV", "testing"),
        ("DATABASE_URL", "sqlite::memory:"),
        ("PROBID_ALLOW_REFRESH", "false"),
        ("CACHE_STORE", "memory"),
        ("QUEUE_CONNECTION", "sync"),
    ])
}
