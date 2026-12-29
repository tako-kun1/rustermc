# rustermc

A Rust host for Paper 1.20.4. `rustermc` starts a JVM inside its own process and
runs the official, unmodified Paper server in it, so Bukkit, Paper and NMS
plugins see the classes they expect. The plan is to move heavy server work into
Rust one piece at a time. **No server logic has been moved to Rust yet.**

No Minecraft or Paper code is included here. Paper is downloaded from PaperMC on
the first run and checked against a pinned SHA-256; Paper then downloads the
Minecraft server from Mojang.

## Run

Needs Rust and Java 17 or newer (`JAVA_HOME`). Tested on Windows 11 with Java 21.

    cargo run --release -- --jvm-arg -Xmx4G

The first run stops and creates `server/eula.txt`. Read the
[Minecraft EULA](https://aka.ms/MinecraftEULA) and, if you agree, set `eula=true`.
Plugins go in `server/plugins`. Arguments after `--` are passed to Paper.

## Test

    cargo test
    cargo run --release -- --server-dir target/smoke-server   # once, then accept the EULA there
    cargo test --release --test smoke -- --ignored --nocapture

The smoke test boots a real server, runs a plugin that uses NMS directly,
queries the server's status, and checks that it stops cleanly.
