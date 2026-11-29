use clap::Parser;
use std::io::{self, Write};
use std::path::PathBuf;

mod app;
mod generator;
mod ui;

#[derive(Parser)]
#[command(name = "newt", version, about = "Scaffold a new project with .devcontainer setup")]
struct Cli {
    /// Project name — a new directory with this name will be created here.
    /// Omit to scaffold into the current directory instead.
    project_name: Option<String>,

    /// Output directory (default: current directory)
    #[arg(short, long)]
    output: Option<PathBuf>,
}

fn validate_project_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("Project name cannot be empty".into());
    }
    if name.starts_with('.') {
        return Err("Project name cannot start with a dot".into());
    }
    if name.contains('/') || name.contains('\\') {
        return Err("Project name cannot contain path separators".into());
    }
    let invalid_chars = ['\0', '/', '\\'];
    for c in invalid_chars {
        if name.contains(c) {
            return Err(format!("Project name contains invalid character: {}", c));
        }
    }
    if name.chars().any(|c| c.is_whitespace()) {
        return Err("Project name cannot contain whitespace".into());
    }
    Ok(())
}

fn confirm_overwrite(subject: &str) -> bool {
    print!("{} already exists. Overwrite it? [y/N]: ", subject);
    io::stdout().flush().ok();
    let mut input = String::new();
    io::stdin().read_line(&mut input).ok();
    matches!(input.trim().to_lowercase().as_str(), "y" | "yes")
}

fn prompt_gitignore_mode() -> Option<app::GitignoreMode> {
    use app::GitignoreMode;
    loop {
        print!(
            ".gitignore already exists. [A]ppend missing entries / [o]verwrite / [s]kip / [q]uit: "
        );
        io::stdout().flush().ok();
        let mut input = String::new();
        if io::stdin().read_line(&mut input).unwrap_or(0) == 0 {
            // EOF: treat as quit rather than looping forever.
            println!();
            return None;
        }
        match input.trim().to_lowercase().as_str() {
            "" | "a" | "append" => return Some(GitignoreMode::Append),
            "o" | "overwrite" => return Some(GitignoreMode::Overwrite),
            "s" | "skip" => return Some(GitignoreMode::Skip),
            "q" | "quit" => return None,
            _ => println!("Please enter a, o, s, or q."),
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    let base_dir = match cli.output {
        Some(p) => p,
        None => std::env::current_dir()?,
    };

    let (project_path, project_name) = match cli.project_name {
        Some(name) => {
            if let Err(e) = validate_project_name(&name) {
                eprintln!("error: {}", e);
                std::process::exit(1);
            }
            let path = base_dir.join(&name);
            (path, name)
        }
        None => {
            let name = base_dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("project")
                .to_string();
            (base_dir, name)
        }
    };

    let dc_path = project_path.join(".devcontainer");
    let replace_devcontainer = dc_path.exists();
    if replace_devcontainer && !confirm_overwrite(".devcontainer/") {
        println!("Aborted.");
        return Ok(());
    }

    let gi_path = project_path.join(".gitignore");
    let gitignore_mode = if gi_path.exists() {
        match prompt_gitignore_mode() {
            Some(mode) => mode,
            None => {
                println!("Aborted.");
                return Ok(());
            }
        }
    } else {
        app::GitignoreMode::Create
    };

    match app::run_wizard(&project_name, gitignore_mode)? {
        Some(answers) => {
            // Only remove the old .devcontainer/ once we know we're replacing it,
            // so cancelling the wizard leaves everything as it was.
            if replace_devcontainer {
                std::fs::remove_dir_all(&dc_path)?;
            }
            generator::generate(&project_path, &answers)?;
            println!("Created: {}", project_path.display());
        }
        None => {
            println!("Cancelled.");
        }
    }

    Ok(())
}