mod jvm;
mod paper;

use anyhow::{bail, Context, Result};
use std::path::PathBuf;

const USAGE: &str = "\
Usage: rustermc [OPTIONS] [-- PAPER_ARGS...]

Options:
  --server-dir <DIR>   Server directory (default: ./server)
  --java-home <DIR>    JDK/JRE to use (default: JAVA_HOME)
  --jvm-arg <ARG>      Extra JVM option, repeatable (e.g. --jvm-arg -Xmx4G)
  -h, --help           Show this help";

struct Options {
    server_dir: PathBuf,
    java_home: Option<PathBuf>,
    jvm_args: Vec<String>,
    paper_args: Vec<String>,
}

fn parse_args(args: impl Iterator<Item = String>) -> Result<Option<Options>> {
    let mut args = args;
    let mut options = Options {
        server_dir: "server".into(),
        java_home: std::env::var_os("JAVA_HOME").map(PathBuf::from),
        jvm_args: Vec::new(),
        paper_args: Vec::new(),
    };
    while let Some(arg) = args.next() {
        let mut value = || args.next().with_context(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--server-dir" => options.server_dir = value()?.into(),
            "--java-home" => options.java_home = Some(value()?.into()),
            "--jvm-arg" => options.jvm_args.push(value()?),
            "-h" | "--help" => return Ok(None),
            "--" => {
                options.paper_args = args.collect();
                break;
            }
            _ => bail!("unknown argument: {arg}\n\n{USAGE}"),
        }
    }
    Ok(Some(options))
}

fn run(options: Options) -> Result<()> {
    let java_home = options
        .java_home
        .context("Java not found: set JAVA_HOME or pass --java-home (Java 17 or newer)")?;
    // Resolve before changing directory, since the path may be relative.
    let libjvm = std::path::absolute(jvm::find_libjvm(&java_home)?)?;

    std::fs::create_dir_all(&options.server_dir)
        .with_context(|| format!("cannot create {}", options.server_dir.display()))?;
    // Paper resolves worlds, plugins and configs against the working directory.
    std::env::set_current_dir(&options.server_dir)?;

    let jar = paper::ensure_jar()?;
    jvm::run_jar(&libjvm, &jar, &options.jvm_args, &options.paper_args)
}

fn main() -> Result<()> {
    let Some(options) = parse_args(std::env::args().skip(1))? else {
        println!("{USAGE}");
        return Ok(());
    };
    // The process's initial thread has a small, platform-defined stack, so the
    // JVM is created on a thread whose stack size we control.
    std::thread::Builder::new()
        .name("jvm-main".into())
        .stack_size(16 * 1024 * 1024)
        .spawn(move || run(options))?
        .join()
        .expect("JVM host thread panicked")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Option<Options>> {
        parse_args(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn splits_jvm_and_paper_args() {
        let o = parse(&["--server-dir", "x", "--jvm-arg", "-Xmx2G", "--", "--port", "1"])
            .unwrap()
            .unwrap();
        assert_eq!(o.server_dir, PathBuf::from("x"));
        assert_eq!(o.jvm_args, ["-Xmx2G"]);
        assert_eq!(o.paper_args, ["--port", "1"]);
    }

    #[test]
    fn rejects_bad_args() {
        assert!(parse(&["--wat"]).is_err());
        assert!(parse(&["--jvm-arg"]).is_err());
    }
}
