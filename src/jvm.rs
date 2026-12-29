//! Creates a JVM inside this process and runs Paper in it.

use anyhow::{bail, Context, Result};
use jni::objects::{JObject, JValue};
use jni::{InitArgsBuilder, JNIEnv, JNIVersion, JavaVM};
use std::io::IsTerminal;
use std::path::{Path, PathBuf};

const PAPERCLIP_MAIN: &str = "io/papermc/paperclip/Main";

pub fn find_libjvm(java_home: &Path) -> Result<PathBuf> {
    let relative = if cfg!(windows) {
        "bin/server/jvm.dll"
    } else if cfg!(target_os = "macos") {
        "lib/server/libjvm.dylib"
    } else {
        "lib/server/libjvm.so"
    };
    let path = java_home.join(relative);
    if !path.is_file() {
        bail!("no JVM library at {}", path.display());
    }
    Ok(path)
}

/// Runs Paperclip's main class and blocks until the server has stopped.
pub fn run_jar(libjvm: &Path, jar: &Path, jvm_args: &[String], paper_args: &[String]) -> Result<()> {
    let mut builder = InitArgsBuilder::new()
        .version(JNIVersion::V8)
        .option(format!("-Djava.class.path={}", jar.display()));
    if cfg!(windows) && !std::io::stdin().is_terminal() {
        // Paper's terminal detection calls isatty(), which on Windows blocks
        // while its console thread is reading a pipe. That hangs shutdown until
        // the pipe is closed. User options come later, so they can override it.
        builder = builder.option("-Dterminal.jline=false");
    }
    for arg in jvm_args {
        builder = builder.option(arg);
    }
    let vm = JavaVM::with_libjvm(builder.build()?, || Ok(libjvm.as_os_str()))
        .with_context(|| format!("cannot start the JVM from {}", libjvm.display()))?;

    {
        let mut env = vm.attach_current_thread_permanently()?;
        if let Err(error) = call_main(&mut env, paper_args) {
            if env.exception_check()? {
                env.exception_describe()?;
                env.exception_clear()?;
            }
            return Err(error).context("Paper failed to start");
        }
    }

    // Paperclip runs the server on its own thread and returns at once.
    // DestroyJavaVM waits for every non-daemon thread to finish.
    // SAFETY: no JNI references or environments are used after this point.
    unsafe { vm.destroy()? };
    Ok(())
}

fn call_main(env: &mut JNIEnv, args: &[String]) -> jni::errors::Result<()> {
    let array = env.new_object_array(args.len() as i32, "java/lang/String", JObject::null())?;
    for (i, arg) in args.iter().enumerate() {
        let arg = env.new_string(arg)?;
        env.set_object_array_element(&array, i as i32, arg)?;
    }
    env.call_static_method(
        PAPERCLIP_MAIN,
        "main",
        "([Ljava/lang/String;)V",
        &[JValue::Object(&array)],
    )?;
    Ok(())
}
