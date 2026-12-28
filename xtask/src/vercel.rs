//! `cargo xtask vercel`: the site laid out as Vercel's Build Output API wants it. Vercel runs this itself for a push (it
//! is the `buildCommand` of apps/web/vercel.json), and anywhere else on Linux it does the same before
//! `vercel deploy --prebuilt`. https://vercel.com/docs/build-output-api
use crate::build::{TARGET, release};
use crate::{Result, run, site};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs, io};

pub fn vercel() -> Result<()> {
    let built = release()?;
    let out = site().join(".vercel/output");
    let (files, function) = (out.join("static"), out.join("functions/site.func"));
    if out.exists() {
        fs::remove_dir_all(&out)?;
    }
    // The CDN has every file but index.html: with it, `/` would be that empty page and never reach the server.
    copy(&built.public, &files)?;
    fs::create_dir_all(function.join("public"))?;
    fs::rename(files.join("index.html"), function.join("public/index.html"))?;
    let program = function.join("executable");
    fs::copy(built.server, &program)?;
    strip(&program)?;
    write(&function.join(".vc-config.json"), &function_config())?;
    write(&out.join("config.json"), &config()?)?;

    // The tables first, then the program that uses them. A preview never touches them.
    if env::var("VERCEL_ENV").as_deref() == Ok("production") {
        run(Command::new(program).arg("migrate"))?;
    }
    println!("{} is ready", out.display());
    Ok(())
}

/// What `vercel build` writes for a program on the crate `vercel_runtime`, with how long it may take and where it runs:
/// beside the database.
fn function_config() -> Value {
    json!({
        "handler": "executable",
        "runtime": "executable",
        "runtimeLanguage": "rust",
        "architecture": "x86_64",
        "supportsResponseStreaming": true,
        "maxDuration": 300,
        "regions": ["iad1"],
        "environment": {},
    })
}

fn config() -> Result<Value> {
    let security: Map<String, Value> = serde_json::from_slice(&fs::read(site().join("headers.json"))?)?;
    Ok(json!({
        "version": 3,
        "routes": [
            { "src": "/.*", "headers": security, "continue": true },
            // The CDN compresses in a hurry. What `dx` took its time for is a quarter less to download, so it goes to every
            // browser that reads it (`br`). Any other gets the file itself, which the CDN then compresses as it can.
            {
                "src": r"/assets/(.+\.wasm)",
                "has": [{ "type": "header", "key": "accept-encoding", "value": { "re": r".*\bbr\b.*" } }],
                "headers": {
                    "content-type": "application/wasm",
                    "content-encoding": "br",
                    "vary": "accept-encoding",
                    // Compressed once and never again: Safari cannot read what was compressed twice.
                    "cache-control": "public, max-age=31536000, immutable, no-transform",
                },
                "dest": "/assets/$1.br",
            },
            { "handle": "filesystem" },
            // Every other address is the program's, as it was asked for.
            { "src": "/(.*)", "dest": "/site", "transforms": [{ "type": "request.path", "op": "set", "args": "/$1" }] },
            // Names in /assets carry a hash of what is in them. One that is gone is no file for a year.
            { "handle": "hit" },
            { "src": "/assets/.*", "headers": { "cache-control": "public, max-age=31536000, immutable" }, "continue": true },
        ],
        "crons": [{ "path": "/api/cron/refresh", "schedule": "* * * * *" }],
    }))
}

/// Without the names in it, a quarter of its size.
fn strip(program: &Path) -> Result<()> {
    let output = Command::new("rustc").args(["--print", "sysroot"]).output()?;
    let sysroot = PathBuf::from(String::from_utf8(output.stdout)?.trim());
    let objcopy = sysroot.join("lib/rustlib").join(TARGET).join("bin/rust-objcopy");
    let mut strip = Command::new(objcopy);
    run(strip
        .env("LD_LIBRARY_PATH", sysroot.join("lib"))
        .arg("--strip-all")
        .arg(program))
}

fn write(path: &Path, value: &Value) -> Result<()> {
    Ok(fs::write(path, serde_json::to_string_pretty(value)? + "\n")?)
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let copy_to = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &copy_to)?;
        // The other compressed ones are for a server of your own. The CDN compresses small files well enough by itself.
        } else if copy_to.extension() != Some("br".as_ref())
            || entry.file_name().to_string_lossy().ends_with(".wasm.br")
        {
            fs::copy(entry.path(), copy_to)?;
        }
    }
    Ok(())
}
