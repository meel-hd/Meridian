use std::process::ExitCode;
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    let arg = std::env::args().nth(1);
    if matches!(arg.as_deref(), Some("db:migrate" | "index:work" | "admin:init")) {
        let _ = tracing_subscriber::fmt()
            .json()
            .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
            .try_init();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build();
        let result = runtime.map_err(anyhow::Error::from).and_then(|rt| {
            rt.block_on(async {
                match arg.as_deref() {
                    Some("db:migrate") => {
                        app::catalog::MIGRATOR.run(app::catalog::pool()?).await?;
                        Ok(())
                    }
                    Some("index:work") => app::worker::run().await,
                    Some("admin:init") => app::admin::initialize().await,
                    _ => unreachable!(),
                }
            })
        });
        return match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        };
    }
    app::configure().run()
}
