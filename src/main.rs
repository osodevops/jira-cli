use clap::{CommandFactory, Parser};
use jira_cli::cli::{Cli, GlobalArgs};
use jira_cli::config::AppConfig;
use jira_cli::error::JiraCliError;
use jira_cli::output::OutputFormat;

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    init_tracing(&cli);

    if cli.command.is_none() {
        let mut command = Cli::command();
        let _ = command.print_help();
        println!();
        return;
    }

    let global = match resolve_global_args(&cli) {
        Ok(global) => global,
        Err(error) => {
            let fallback = fallback_global_args(&cli);
            exit_with_error(error, &fallback);
        }
    };
    let command = cli.command.expect("checked above");

    if let Err(error) = jira_cli::cli::dispatch(command, &global).await {
        exit_with_error(error, &global);
    }
}

fn resolve_global_args(cli: &Cli) -> jira_cli::error::Result<GlobalArgs> {
    let config = AppConfig::load(cli.config.as_deref())?;
    let active_profile = config.active_profile_name(cli.profile.as_deref());
    let profile = active_profile
        .as_deref()
        .and_then(|name| config.config_file.profiles.get(name))
        .cloned();

    let output = match cli.output {
        Some(output) => output,
        None => parse_output_format(&config.config_file.default.output_format)?,
    };
    let page_size = cli
        .page_size
        .unwrap_or(config.config_file.default.page_size)
        .max(1);
    let max = if cli.all {
        cli.max
    } else {
        cli.max.or(Some(config.config_file.default.max_results))
    };
    let site = cli
        .site
        .clone()
        .or_else(|| std::env::var("JIRA_SITE").ok())
        .or_else(|| profile.as_ref().map(|profile| profile.site.clone()))
        .filter(|site| !site.is_empty());

    Ok(GlobalArgs {
        profile: active_profile.or_else(|| cli.profile.clone()),
        site,
        output,
        compact: cli.compact,
        fields: cli.fields.clone(),
        no_color: cli.no_color
            || config
                .config_file
                .default
                .color
                .eq_ignore_ascii_case("never"),
        no_input: cli.no_input || config.config_file.default.no_input,
        quiet: cli.quiet,
        verbose: cli.verbose,
        dry_run: cli.dry_run,
        debug_curl: cli.debug_curl,
        config_path: cli.config.clone(),
        page_size,
        max,
        all: cli.all,
        retry_max: config.config_file.rate_limit.retry_max,
    })
}

fn fallback_global_args(cli: &Cli) -> GlobalArgs {
    GlobalArgs {
        profile: cli.profile.clone(),
        site: cli.site.clone(),
        output: cli.output.unwrap_or(OutputFormat::Auto),
        compact: cli.compact,
        fields: cli.fields.clone(),
        no_color: cli.no_color,
        no_input: cli.no_input,
        quiet: cli.quiet,
        verbose: cli.verbose,
        dry_run: cli.dry_run,
        debug_curl: cli.debug_curl,
        config_path: cli.config.clone(),
        page_size: cli.page_size.unwrap_or(50),
        max: cli.max,
        all: cli.all,
        retry_max: jira_cli::rate_limit::DEFAULT_MAX_RETRIES,
    }
}

fn parse_output_format(raw: &str) -> jira_cli::error::Result<OutputFormat> {
    <OutputFormat as clap::ValueEnum>::from_str(raw, true).map_err(|_| {
        JiraCliError::config(format!(
            "invalid default.output_format `{raw}`; expected auto, table, json, jsonl, csv, tsv, yaml, or plain"
        ))
    })
}

fn init_tracing(cli: &Cli) {
    let filter = match cli.verbose {
        0 => "jira_cli=warn",
        1 => "jira_cli=info",
        _ => "jira_cli=debug",
    };

    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(filter));

    if cli.log_format == jira_cli::cli::LogFormat::Json {
        tracing_subscriber::fmt()
            .json()
            .with_env_filter(env_filter)
            .with_target(false)
            .init();
    } else {
        tracing_subscriber::fmt()
            .with_env_filter(env_filter)
            .with_target(false)
            .init();
    }
}

fn exit_with_error(error: JiraCliError, global: &GlobalArgs) -> ! {
    let code = error.exit_code();

    if global.output.resolved().is_machine_readable() {
        eprintln!("{}", error.to_json_string(global.compact));
    } else {
        eprintln!("{error}");
        if let Some(hint) = error.hint() {
            eprintln!("hint: {hint}");
        }
    }

    std::process::exit(code);
}
