//! Window requests keep the embedded prompt and its system command session alive.
use platform::shell_control::LocalConnection;
use std::io;
use std::time::{Duration, Instant};
use workspace_protocol::transport::Framed;

pub(crate) const ENDPOINT_ENV: &str = "TUNDRA_COMMAND_LINE_OPEN";
pub(crate) const MAX_BYTES: usize = 64 * 1024;

pub(super) fn run(args: &[String]) -> Option<i32> {
    let rest = match args {
        [help, topic] if help == "help" && topic == "open" => &[][..],
        [verb, rest @ ..] if verb == "open" => rest,
        _ => return None,
    };
    if rest.is_empty() || matches!(rest, [arg] if matches!(arg.as_str(), "-h" | "--help" | "help"))
    {
        println!("{}", i18n::tr!("app-command-line-open-help"));
        return Some(0);
    }
    let name = rest.join(" ");
    let result = if name.trim().is_empty() || name.chars().any(char::is_control) {
        Err(i18n::tr!("app-command-line-open-unknown"))
    } else if let Ok(address) = std::env::var(ENDPOINT_ENV) {
        request(&address, &name).unwrap_or_else(|error| {
            Err(i18n::tr!(
                "shell-lifecycle-request-failed",
                reason = error.to_string()
            ))
        })
    } else {
        Err(i18n::tr!("shell-lifecycle-unavailable"))
    };
    if let Err(reason) = result {
        let message = super::diagnostic::marked(args, 1, "/", &reason);
        eprintln!("{message}\n{}", i18n::tr!("app-command-line-open-help"));
        return Some(1);
    }
    Some(0)
}

fn request(address: &str, name: &str) -> io::Result<Result<(), String>> {
    let (pid, endpoint): (u32, String) = serde_json::from_str(address)?;
    let mut channel = Framed::new(LocalConnection::connect(&endpoint, pid)?, MAX_BYTES);
    channel.queue(&name)?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(2) {
        if let Some(reply) = channel.poll()?.pop() {
            return Ok(reply);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Err(io::ErrorKind::TimedOut.into())
}
