//! Mint five-minute curl header files with a new key, then discard the private key.
#[path = "../support/demo_issuer.rs"]
mod demo_issuer;
use demo_issuer::DemoIssuer;
use std::{
    env,
    fs::OpenOptions,
    io::{self, Write},
    path::Path,
};

fn write_new(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path)?.write_all(data)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = env::args_os()
        .nth(1)
        .ok_or("usage: demo_issuer <empty private directory>")?;
    let out = Path::new(&dir);
    let issuer = DemoIssuer::fresh()?;
    write_new(&out.join("public.pem"), issuer.public_pem.as_bytes())?;
    for (file, scope) in [
        ("read.header", "reports:read"),
        ("write.header", "reports:write"),
    ] {
        let token = issuer.sign(&DemoIssuer::claims(scope), "at+jwt")?;
        write_new(
            &out.join(file),
            format!("Authorization: Bearer {token}\n").as_bytes(),
        )?;
    }
    println!("Wrote public.pem and two curl header files. Tokens expire in five minutes.");
    Ok(())
}
