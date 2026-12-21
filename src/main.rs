use std::process::ExitCode;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    // Keep Laravel's developer commands, but replace the default HTTP server with MCP.
    if std::env::args_os().len() > 1 {
        return app::configure().run();
    }

    match serve() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Probid: {error}");
            ExitCode::FAILURE
        }
    }
}

#[tokio::main]
async fn serve() -> laravel::Result<()> {
    use rmcp::ServiceExt;

    let app = app::configure().try_create()?;
    app.boot().await?;
    let server = app::routes::mcp::Server::new(app);
    server.serve(rmcp::transport::stdio()).await?.waiting().await?;
    Ok(())
}
