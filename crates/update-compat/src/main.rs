use std::path::Path;

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let code = match args.as_slice() {
        [flag] if flag == "__update-probe" => cli::write_update_probe(&mut std::io::stdout()),
        [mode, manifest, pid] if mode == "__apply-update" || mode == "__recover-update" => {
            let Some(pid) = pid.to_str().and_then(|pid| pid.parse().ok()) else {
                std::process::exit(2);
            };
            if let Err(error) = platform::LaunchOptions::inherited()
                .and_then(|options| options.install(platform::native_platform().as_ref()))
            {
                eprintln!("{error}");
                std::process::exit(1);
            }
            cli::run_update_helper(
                Path::new(manifest),
                pid,
                mode == "__recover-update",
                &mut std::io::stderr(),
            )
        }
        _ => 2,
    };
    std::process::exit(code);
}
