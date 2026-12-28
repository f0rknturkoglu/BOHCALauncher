//! Makes the key for updates and signs releases with it. Used by scripts\package-windows.ps1.
//!
//!   sign_update new-key <secret key file>       writes a new key, prints the public half
//!   sign_update sign <secret key file> <file>   writes <file>.sig
use anyhow::{Context, Result, bail, ensure};
use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair};
use bohca_metadata::updates::{PUBLIC_KEY, from_hex, to_hex, verified};
use std::{fs, io::Write, path::Path};

const NOTE: &str = "# Secret key for BOHCA updates. Keep a copy offline and never share it.";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["new-key", key] => new_key(Path::new(key)),
        ["sign", key, file] => sign(Path::new(key), file),
        _ => bail!("Use: new-key <secret key file> | sign <secret key file> <file>"),
    }
}

fn new_key(path: &Path) -> Result<()> {
    let key = Ed25519KeyPair::generate()?;
    // An existing key is never replaced: installed copies of BOHCA know only that one.
    let mut file = fs::File::create_new(path)
        .with_context(|| format!("{} cannot be created", path.display()))?;
    writeln!(file, "{NOTE}\n{}", to_hex(key.to_pkcs8v1()?.as_ref()))?;
    file.sync_all()?;
    println!("{}", to_hex(key.public_key().as_ref()));
    Ok(())
}

fn sign(key: &Path, file: &str) -> Result<()> {
    let text = fs::read_to_string(key).context("Read the secret key")?;
    let secret = text
        .lines()
        .find(|line| !line.starts_with('#'))
        .context("The key file is empty")?;
    let key = Ed25519KeyPair::from_pkcs8(&from_hex(secret)?)
        .map_err(|_| anyhow::anyhow!("The key file is damaged"))?;
    let public = to_hex(key.public_key().as_ref());
    ensure!(
        public == PUBLIC_KEY.trim(),
        "This key does not belong to the public key in BOHCA"
    );
    let content = fs::read(file)?;
    let signature = to_hex(key.sign(&content).as_ref());
    // What BOHCA would refuse must not be published.
    let update = verified(&content, &signature, PUBLIC_KEY)?;
    fs::write(format!("{file}.sig"), format!("{signature}\n"))?;
    println!("Signed the update information for {}", update.version);
    Ok(())
}
