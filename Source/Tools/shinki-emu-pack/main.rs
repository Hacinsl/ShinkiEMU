use anyhow::Result;
use clap::{Parser, Subcommand};
use shinki_emu_pack::{Assemble, assemble, inspect, verify};
use std::path::PathBuf;

#[derive(Parser)]
#[command(about = "Assemble native cores into a ShinkiEMU mobile base package")]
struct Cli {
    #[command(subcommand)]
    command: Action,
}

#[derive(Subcommand)]
enum Action {
    Inspect { bundle: PathBuf },
    Assemble(Box<Assemble>),
    Verify { bundle: PathBuf },
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Action::Inspect { bundle } => {
            println!("{}", serde_json::to_string_pretty(&inspect(&bundle)?)?)
        }
        Action::Assemble(args) => assemble(&args)?,
        Action::Verify { bundle } => {
            verify(&bundle)?;
            println!("Verified {}", bundle.display());
        }
    }
    Ok(())
}

#[test]
fn signing_options_require_a_complete_configuration() {
    let parse = |extra: &[&str]| {
        let mut argv = vec![
            "shinki-pack",
            "assemble",
            "--base",
            "base.hap",
            "--out",
            "out.hap",
        ];
        argv.extend_from_slice(extra);
        Cli::try_parse_from(argv)
    };
    assert!(parse(&["--ohos-sign-tool", "sign.jar"]).is_err());
    assert!(parse(&["--ohos-java", "java"]).is_err());
    let cli = parse(&[
        "--ohos-sign-tool",
        "sign.jar",
        "--ohos-java",
        "java",
        "--ohos-keystore",
        "app.p12",
        "--ohos-keystore-pwd",
        "store",
        "--ohos-key-alias",
        "app",
        "--ohos-key-pwd",
        "key",
        "--ohos-cert",
        "app.cer",
        "--ohos-profile",
        "profile.p7b",
    ])
    .unwrap();
    let Action::Assemble(options) = cli.command else {
        panic!("expected assemble")
    };
    assert!(options.ohos.config().unwrap().is_some());
    assert!(parse(&["--codesign-identity", "-"]).is_ok());
}
