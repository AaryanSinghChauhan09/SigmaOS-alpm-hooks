#![forbid(unsafe_code)]
//! SigmaOS-alpm-hooks — pacman hook tool.
//!
//! Commands:
//!   parse <file.hook>              show trigger + actions
//!   list [dir]                     parse all *.hook in dir (default /etc/pacman.d/hooks)
//!   match <file.hook> <OP> [pkg..] does the hook fire for this transaction?
//!   run <file.hook> <OP> [pkg..]   run matching actions, feeding ALPM stdin format

use sigmaos_alpm_hooks::hookfile::HookFile;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

fn out(s: &str) {
    let _ = writeln!(std::io::stdout().lock(), "{s}");
}

fn print_hook(h: &HookFile) {
    out(&format!("{} ({})", h.path, h.trigger.hook_type));
    out(&format!(
        "  trigger: op={} type={} targets=[{}] ignore=[{}]",
        h.trigger.operations.join(","),
        h.trigger.hook_type,
        h.trigger.targets.join(","),
        h.trigger.ignore_targets.join(",")
    ));
    for a in &h.actions {
        out(&format!(
            "  action {:?}: {} — {}",
            a.when, a.description, a.exec
        ));
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: sigmaos-alpm-hooks parse|list|match|run ...");
        return ExitCode::from(2);
    }
    match args[0].as_str() {
        "parse" => {
            let path = PathBuf::from(&args[1]);
            match HookFile::load(&path) {
                Ok(h) => {
                    print_hook(&h);
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "list" => {
            let dir = args
                .get(1)
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/etc/pacman.d/hooks"));
            let hooks = HookFile::load_dir(&dir);
            if hooks.is_empty() {
                eprintln!("no hooks in {}", dir.display());
                return ExitCode::FAILURE;
            }
            for h in &hooks {
                print_hook(h);
            }
            ExitCode::SUCCESS
        }
        "match" | "run" => {
            if args.len() < 3 {
                eprintln!(
                    "usage: sigmaos-alpm-hooks {0} <file.hook> <OP> [pkg..]",
                    args[0]
                );
                return ExitCode::from(2);
            }
            let path = PathBuf::from(&args[1]);
            let op = args[2].clone();
            let pkgs: Vec<String> = args[3..].to_vec();
            let h = match HookFile::load(&path) {
                Ok(h) => h,
                Err(e) => {
                    eprintln!("error: {e}");
                    return ExitCode::FAILURE;
                }
            };
            if !h.matches(&op, &pkgs) {
                out("no match");
                return ExitCode::SUCCESS;
            }
            out("match");
            if args[0] == "match" {
                return ExitCode::SUCCESS;
            }
            // run actions for both phases? ALPM runs Pre then Post around the
            // transaction — here we run the phase implied by op position is
            // unknown, so run all actions in file order.
            let mut input = format!("{op}\n");
            for p in &pkgs {
                input.push_str(p);
                input.push('\n');
            }
            for a in &h.actions {
                let mut parts = a.exec.split_whitespace();
                let Some(prog) = parts.next() else { continue };
                let argv: Vec<&str> = parts.collect();
                eprintln!("running: {} {}", prog, argv.join(" "));
                let child = std::process::Command::new(prog)
                    .args(&argv)
                    .stdin(std::process::Stdio::piped())
                    .spawn();
                match child {
                    Ok(mut c) => {
                        if let Some(mut stdin) = c.stdin.take() {
                            let _ = stdin.write_all(input.as_bytes());
                        }
                        match c.wait() {
                            Ok(status) if status.success() => {}
                            Ok(status) => {
                                eprintln!("hook exited {status}");
                                return ExitCode::FAILURE;
                            }
                            Err(e) => {
                                eprintln!("wait failed: {e}");
                                return ExitCode::FAILURE;
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("spawn failed: {e}");
                        return ExitCode::FAILURE;
                    }
                }
            }
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("unknown command: {}", args[0]);
            ExitCode::from(2)
        }
    }
}
