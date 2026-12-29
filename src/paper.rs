//! Fetches the official Paper jar. It is never redistributed with rustermc.

use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::PathBuf;

const JAR_NAME: &str = "paper-1.20.4-499.jar";
const SHA256: &str = "cabed3ae77cf55deba7c7d8722bc9cfd5e991201c211665f9265616d9fe5c77b";
const MAX_SIZE: u64 = 100 * 1024 * 1024;

fn matches_checksum(bytes: &[u8]) -> bool {
    format!("{:x}", Sha256::digest(bytes)) == SHA256
}

/// Returns the pinned Paper jar in the current directory, downloading it if
/// it is missing or damaged.
pub fn ensure_jar() -> Result<PathBuf> {
    let path = PathBuf::from(JAR_NAME);
    if path.exists() {
        if matches_checksum(&std::fs::read(&path)?) {
            return Ok(path);
        }
        eprintln!("[rustermc] {JAR_NAME} is damaged, downloading it again");
    }

    let url = format!("https://fill-data.papermc.io/v1/objects/{SHA256}/{JAR_NAME}");
    eprintln!("[rustermc] Downloading {url}");
    let mut bytes = Vec::new();
    ureq::get(&url)
        .set("User-Agent", "generic-server-launcher/0.1")
        .call()
        .context("cannot download Paper")?
        .into_reader()
        .take(MAX_SIZE)
        .read_to_end(&mut bytes)
        .context("Paper download was interrupted")?;
    ensure!(matches_checksum(&bytes), "downloaded Paper jar has the wrong checksum");

    // Rename into place so an interrupted write never looks like a full jar.
    let partial = path.with_extension("jar.part");
    std::fs::write(&partial, &bytes)?;
    std::fs::rename(&partial, &path)?;
    Ok(path)
}
