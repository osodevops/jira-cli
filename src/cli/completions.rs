use crate::cache::{CacheNamespace, CacheStore, CompletionKind};
use crate::cli::Cli;
use crate::cli::GlobalArgs;
use crate::error::Result;
use clap::{Args, CommandFactory, Subcommand, ValueEnum};
use clap_complete::{generate, shells};
use clap_complete_nushell::Nushell;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Subcommand)]
pub enum CompletionCommands {
    /// Generate shell completions
    Shell {
        #[arg(value_enum)]
        shell: CompletionShell,
    },
    /// Print cache-backed dynamic completion candidates
    Dynamic(DynamicCompletionArgs),
    /// Generate a man page
    Man {
        #[arg(long, default_value = ".")]
        dir: PathBuf,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CompletionShell {
    Bash,
    Zsh,
    Fish,
    Powershell,
    Nushell,
}

#[derive(Debug, Clone, Args)]
pub struct DynamicCompletionArgs {
    #[arg(value_enum)]
    pub kind: DynamicCompletionKind,
    pub prefix: Option<String>,
    #[arg(long, default_value_t = 50)]
    pub limit: usize,
    #[arg(long)]
    pub values_only: bool,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum DynamicCompletionKind {
    Project,
    Field,
    User,
    Board,
    Sprint,
    Status,
}

impl From<DynamicCompletionKind> for CompletionKind {
    fn from(kind: DynamicCompletionKind) -> Self {
        match kind {
            DynamicCompletionKind::Project => Self::Project,
            DynamicCompletionKind::Field => Self::Field,
            DynamicCompletionKind::User => Self::User,
            DynamicCompletionKind::Board => Self::Board,
            DynamicCompletionKind::Sprint => Self::Sprint,
            DynamicCompletionKind::Status => Self::Status,
        }
    }
}

pub fn execute(command: CompletionCommands, global: &GlobalArgs) -> Result<()> {
    match command {
        CompletionCommands::Shell { shell } => {
            let mut cmd = Cli::command();
            let name = cmd.get_name().to_string();
            match shell {
                CompletionShell::Bash => generate(shells::Bash, &mut cmd, name, &mut io::stdout()),
                CompletionShell::Zsh => generate(shells::Zsh, &mut cmd, name, &mut io::stdout()),
                CompletionShell::Fish => generate(shells::Fish, &mut cmd, name, &mut io::stdout()),
                CompletionShell::Powershell => {
                    generate(shells::PowerShell, &mut cmd, name, &mut io::stdout());
                }
                CompletionShell::Nushell => {
                    generate(Nushell, &mut cmd, name, &mut io::stdout());
                }
            }
            Ok(())
        }
        CompletionCommands::Dynamic(args) => dynamic(args, global),
        CompletionCommands::Man { dir } => {
            std::fs::create_dir_all(&dir)?;
            let cmd = Cli::command();
            render_command_manpages(&cmd, "jira", "jira", &dir)?;
            Ok(())
        }
    }
}

fn dynamic(args: DynamicCompletionArgs, global: &GlobalArgs) -> Result<()> {
    let namespace = CacheNamespace::from_global(global)?;
    if namespace.site.is_empty() {
        return Ok(());
    }
    let Ok(store) = CacheStore::open(global) else {
        return Ok(());
    };
    let candidates = store.completion_candidates(
        &namespace,
        args.kind.into(),
        args.prefix.as_deref(),
        args.limit,
    )?;
    for candidate in candidates {
        if args.values_only {
            println!("{}", candidate.value);
        } else if let Some(description) = candidate.description.filter(|value| !value.is_empty()) {
            println!("{}\t{}", candidate.value, description);
        } else {
            println!("{}", candidate.value);
        }
    }
    Ok(())
}

fn render_command_manpages(
    cmd: &clap::Command,
    page_name: &str,
    invocation: &str,
    dir: &Path,
) -> Result<()> {
    let page_cmd = cmd
        .clone()
        .name(page_name.to_string())
        .bin_name(invocation.to_string())
        .disable_help_subcommand(true);

    let man = clap_mangen::Man::new(page_cmd);
    let mut buffer = Vec::new();
    man.render(&mut buffer)?;
    std::fs::write(dir.join(format!("{page_name}.1")), buffer)?;

    for subcommand in cmd.get_subcommands() {
        let subcommand_name = format!("{page_name}-{}", subcommand.get_name());
        let subcommand_invocation = format!("{invocation} {}", subcommand.get_name());
        render_command_manpages(subcommand, &subcommand_name, &subcommand_invocation, dir)?;
    }

    Ok(())
}
