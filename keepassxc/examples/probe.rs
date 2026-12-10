//! Proof of concept: talk to KeePassXC through keepassxc-proxy.
//!
//!   KPXC_PROXY=<path to keepassxc-proxy(.exe)> KPXC_ASSOC=<file> probe associate
//!   ... probe list
//!   ... probe get <uuid>
//!
//! KPXC_ASSOC holds the association (id and identification key) as two lines. It grants access
//! to the unlocked database, so keep it private; KeePassXC can revoke it under Database
//! Settings > Browser Integration.

use keepassxc_plsqldev::protocol::{Association, Session};
use std::time::Instant;

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn load(path: &str) -> Result<Association, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e} (run 'associate' first)"))?;
    let mut lines = text.lines();
    Association::from_parts(lines.next().unwrap_or(""), lines.next().unwrap_or(""))
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        println!("usage: probe associate | list | get <uuid> | add-test   (env: KPXC_PROXY, KPXC_ASSOC)");
        return Ok(());
    };
    let proxy = std::env::var("KPXC_PROXY").map_err(|_| "set KPXC_PROXY to the keepassxc-proxy path")?;
    let assoc_path = std::env::var("KPXC_ASSOC").map_err(|_| "set KPXC_ASSOC to the association file")?;

    let t = Instant::now();
    let mut s = Session::connect(&proxy)?;
    eprintln!("connected ({:.2}s)", t.elapsed().as_secs_f64());

    match cmd {
        "associate" => {
            eprintln!("approve the request in KeePassXC and give it a name...");
            let a = s.associate()?;
            std::fs::write(&assoc_path, format!("{}\n{}\n", a.id, a.secret_b64())).map_err(|e| e.to_string())?;
            println!("associated as '{}', saved to {assoc_path}", a.id);
        }
        "list" => {
            let a = load(&assoc_path)?;
            s.test_associate(&a)?;
            let t = Instant::now();
            let entries = s.database_entries()?;
            eprintln!("{} entries ({:.2}s)", entries.len(), t.elapsed().as_secs_f64());
            for e in entries {
                println!("{}\t{}\t{}", e.uuid, e.title, e.url);
            }
        }
        "get" => {
            let uuid = args.get(1).ok_or("get needs a uuid")?;
            let a = load(&assoc_path)?;
            s.test_associate(&a)?;
            let t = Instant::now();
            let (login, password) = s.login_by_uuid(std::slice::from_ref(&a), uuid)?;
            println!(
                "login '{login}', password {} characters ({:.2}s)",
                password.chars().count(),
                t.elapsed().as_secs_f64()
            );
        }
        "add-test" => {
            // Made-up data only: checks how KeePassXC titles and files an entry made by set-login.
            let a = load(&assoc_path)?;
            s.test_associate(&a)?;
            s.add_login("oracle://tester@ZZTEST?proxies=X_ONE", "tester", "not-a-real-password", None)?;
            println!("added a test entry; run 'list' to see its title");
        }
        other => return Err(format!("unknown command '{other}' (must be one of: associate, list, get)")),
    }
    Ok(())
}
