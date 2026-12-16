//! Release check. Verify the signed installer with the public key shipped in the app.
use base64::{engine::general_purpose::STANDARD, Engine};
use minisign_verify::{PublicKey, Signature};
use std::{env, error::Error, fs, path::PathBuf};

fn decode(input: &str) -> Result<String, Box<dyn Error>> {
    Ok(String::from_utf8(STANDARD.decode(input.trim())?)?)
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    let config: serde_json::Value =
        serde_json::from_slice(&fs::read(args.next().ok_or("Expected tauri.conf.json")?)?)?;
    let dir = PathBuf::from(args.next().ok_or("Expected installer directory")?);
    let version = config["version"].as_str().ok_or("Missing version")?;
    let name = format!("VoiceType_{version}_x64-setup.exe");
    let key = config["plugins"]["updater"]["pubkey"]
        .as_str()
        .ok_or("Missing updater key")?;
    let public = PublicKey::decode(&decode(key)?)?;
    let sig = Signature::decode(&decode(&fs::read_to_string(
        dir.join(format!("{name}.sig")),
    )?)?)?;
    public.verify(&fs::read(dir.join(name))?, &sig, true)?;
    let expected = format!("version:{version}");
    if !sig
        .trusted_comment()
        .split('\t')
        .any(|field| field == expected)
    {
        return Err("Signature does not match the release version".into());
    }
    println!("Verified VoiceType v{version} installer and signed version.");
    Ok(())
}
