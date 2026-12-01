//! `sembrance`: reformat prose with semantic line breaks.

mod config;

use std::io::{self, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};

use anstream::{AutoStream, ColorChoice};
use anstyle::{AnsiColor, Style};
use anyhow::{Context, Result, bail};
use clap::{Parser, ValueEnum};
use rayon::prelude::*;
use sembrance_code::{CodeOptions, LangSpec, Scope};
use sembrance_core::{Mode, Options};

use config::{Comments, Config, ModeName};

#[derive(Parser, Debug)]
#[command(
    name = "sembrance",
    version,
    about = "Reformat prose with semantic line breaks (https://sembr.org/).",
    long_about = "Reformat prose with semantic line breaks (https://sembr.org/): \
                  one sentence per line, with long sentences split at clause boundaries.\n\n\
                  Handles Markdown and reStructuredText files and the comments and docstrings of source code. \
                  Only whitespace inside prose is ever changed, and every result is checked \
                  by parsing it again."
)]
struct Cli {
    /// Files or directories to format in place. Reads stdin when empty or `-`.
    paths: Vec<PathBuf>,

    /// Don't write files; exit with status 1 if any file would change.
    #[arg(long)]
    check: bool,

    /// Don't write files; print a unified diff of the changes.
    /// Colored on terminals that support it; `NO_COLOR` turns that off.
    #[arg(long)]
    diff: bool,

    /// Maximum line width, including indentation and comment markers.
    /// `0` or `none` means unlimited: one sentence per line.
    #[arg(short, long, value_parser = parse_width)]
    width: Option<usize>,

    /// Ignore existing line breaks and lay paragraphs out from scratch.
    #[arg(long, conflicts_with = "insert_only")]
    reflow: bool,

    /// Never remove an existing line break; only add missing ones.
    #[arg(long)]
    insert_only: bool,

    /// Also break after every `;`, `:` and spaced dash, even in short sentences.
    #[arg(long)]
    clause_breaks: bool,

    /// Let a line run up to PCT percent over the width (default 10) when
    /// that keeps a clause from being split mid-way. Clause boundaries are
    /// still preferred. Give a value as `--lenient=15`.
    #[arg(
        long,
        value_name = "PCT",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "10"
    )]
    lenient: Option<u32>,

    /// Which comments to rewrap in source files.
    #[arg(long, value_enum)]
    comments: Option<CommentsArg>,

    /// Natural language of the prose, for sentence detection (ISO 639-1).
    #[arg(long)]
    locale: Option<String>,

    /// Additional abbreviation after which a sentence never ends (repeatable).
    #[arg(long = "abbrev", value_name = "WORD")]
    abbreviations: Vec<String>,

    /// Syntax of stdin, or override detection for all files:
    /// `markdown`, `rst`, `text`, or a programming language name.
    #[arg(long)]
    syntax: Option<String>,

    /// File name to assume for stdin, used to pick the syntax and config.
    #[arg(long)]
    stdin_filename: Option<PathBuf>,

    /// Use this config file instead of discovering `sembrance.toml`.
    #[arg(long)]
    config: Option<PathBuf>,

    /// Don't read any config file.
    #[arg(long, conflicts_with = "config")]
    no_config: bool,

    /// Print the supported programming languages and exit.
    #[arg(long)]
    list_languages: bool,

    /// Only print errors.
    #[arg(short, long)]
    quiet: bool,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum CommentsArg {
    All,
    DocOnly,
    None,
}

#[derive(Clone, Copy)]
enum Syntax {
    Markdown,
    Rst,
    Text,
    Code(&'static LangSpec),
}

struct Settings {
    base: Options,
    comments: Comments,
    config: Config,
    syntax: Option<Syntax>,
}

impl Settings {
    fn for_syntax(&self, syntax: Syntax) -> (Options, Comments) {
        let mut opts = self.base.clone();
        let mut comments = self.comments;
        if let Syntax::Code(spec) = syntax
            && let Some(lang) = self.config.lang.get(spec.name)
        {
            if let Some(w) = lang.width {
                opts.width = w;
            }
            if let Some(c) = lang.comments {
                comments = c;
            }
        }
        (opts, comments)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("sembrance: error: {e:#}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<ExitCode> {
    let cli = Cli::parse();
    if cli.list_languages {
        for name in sembrance_code::available() {
            println!("{name}");
        }
        return Ok(ExitCode::SUCCESS);
    }
    let settings = settings(&cli)?;
    let stdin = cli.paths.is_empty() || cli.paths.iter().any(|p| p == Path::new("-"));
    if stdin {
        if cli.paths.len() > 1 {
            bail!("`-` (stdin) cannot be combined with other paths");
        }
        if cli.paths.is_empty() && io::stdin().is_terminal() {
            bail!("no paths given and stdin is a terminal; try `sembrance --help`");
        }
        return format_stdin(&cli, &settings);
    }
    format_paths(&cli, &settings)
}

fn settings(cli: &Cli) -> Result<Settings> {
    let config = if cli.no_config {
        Config::default()
    } else if let Some(path) = &cli.config {
        config::load(path)?
    } else {
        let start = cli
            .stdin_filename
            .as_deref()
            .and_then(Path::parent)
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        match config::discover(&start) {
            Some(path) => config::load(&path)?,
            None => Config::default(),
        }
    };
    let mode = if cli.reflow {
        Mode::Reflow
    } else if cli.insert_only {
        Mode::InsertOnly
    } else {
        match config.mode {
            Some(ModeName::Reflow) => Mode::Reflow,
            Some(ModeName::InsertOnly) => Mode::InsertOnly,
            Some(ModeName::Keep) | None => Mode::Keep,
        }
    };
    let mut extra_abbreviations = config.extra_abbreviations.clone();
    extra_abbreviations.extend(cli.abbreviations.iter().cloned());
    let base = Options {
        width: cli.width.or(config.width).unwrap_or(80),
        mode,
        lang: cli
            .locale
            .clone()
            .or(config.locale.clone())
            .unwrap_or_else(|| "en".into()),
        extra_abbreviations,
        clause_breaks: cli.clause_breaks || config.clause_breaks.unwrap_or(false),
        lenient_percent: cli.lenient.or(config.lenient).unwrap_or(0),
    };
    if base.lenient_percent > 50 {
        bail!("--lenient must be at most 50 (percent)");
    }
    check_width(base.width, "width")?;
    for (name, lang) in &config.lang {
        if let Some(w) = lang.width {
            check_width(w, &format!("[lang.{name}] width"))?;
        }
    }
    let comments = match cli.comments {
        Some(CommentsArg::All) => Comments::All,
        Some(CommentsArg::DocOnly) => Comments::DocOnly,
        Some(CommentsArg::None) => Comments::None,
        None => config.comments.unwrap_or(Comments::All),
    };
    let syntax = cli.syntax.as_deref().map(parse_syntax).transpose()?;
    Ok(Settings {
        base,
        comments,
        config,
        syntax,
    })
}

/// `--width`: a number of columns, or `0`/`none`/`unlimited` for no limit.
fn parse_width(s: &str) -> Result<usize, String> {
    match s.to_ascii_lowercase().as_str() {
        "none" | "unlimited" | "inf" | "infinite" => Ok(sembrance_core::UNLIMITED),
        n => n
            .parse()
            .map_err(|_| format!("`{s}` is not a number of columns or `none`")),
    }
}

fn check_width(width: usize, what: &str) -> Result<()> {
    if width != sembrance_core::UNLIMITED && width < 20 {
        bail!("{what} must be at least 20, or 0 / \"none\" for unlimited");
    }
    Ok(())
}

fn parse_syntax(name: &str) -> Result<Syntax> {
    Ok(match name.to_ascii_lowercase().as_str() {
        "markdown" | "md" => Syntax::Markdown,
        "rst" | "rest" | "restructuredtext" => Syntax::Rst,
        "text" | "txt" | "plain" => Syntax::Text,
        other => match sembrance_code::by_name(other) {
            Some(spec) => Syntax::Code(spec),
            None => bail!(
                "unknown syntax `{name}`; expected markdown, rst, text, or one of: {}",
                sembrance_code::available().collect::<Vec<_>>().join(", ")
            ),
        },
    })
}

/// Pick the syntax of a file by its name. `explicit` paths (named on the
/// command line) may also be plain text.
fn detect(path: &Path, explicit: bool) -> Option<Syntax> {
    let ext = path.extension()?.to_str()?;
    match ext.to_ascii_lowercase().as_str() {
        "md" | "markdown" | "mdown" | "mkd" | "mkdn" => Some(Syntax::Markdown),
        "rst" | "rest" => Some(Syntax::Rst),
        "txt" | "text" if explicit => Some(Syntax::Text),
        _ => sembrance_code::by_extension(ext).map(Syntax::Code),
    }
}

struct Outcome {
    output: String,
    warnings: Vec<String>,
}

fn format_text(src: &str, syntax: Syntax, settings: &Settings) -> Result<Option<Outcome>> {
    let (opts, comments) = settings.for_syntax(syntax);
    let mut warnings = Vec::new();
    let output = match syntax {
        Syntax::Markdown => {
            let (out, report) =
                sembrance_markdown::format_with(src, &opts, sembrance_markdown::Flavor::Plain);
            reverted_warnings(&mut warnings, report.reverted, &report.reverted_lines);
            out
        }
        Syntax::Rst => {
            let (out, report) = sembrance_rst::format_with_report(src, &opts);
            reverted_warnings(&mut warnings, report.reverted, &report.reverted_lines);
            out
        }
        Syntax::Text => sembrance_core::format_plain(src, &opts),
        Syntax::Code(spec) => {
            let scope = match comments {
                Comments::None => return Ok(None),
                Comments::DocOnly => Scope::DocOnly,
                Comments::All => Scope::All,
            };
            let (out, report) =
                sembrance_code::format(src, spec, &CodeOptions { core: opts, scope })?;
            if report.reverted {
                warnings.push(
                    " some comments left unchanged because the result failed verification".into(),
                );
            }
            out
        }
    };
    Ok(Some(Outcome { output, warnings }))
}

fn reverted_warnings(warnings: &mut Vec<String>, reverted: usize, lines: &[usize]) {
    for line in lines {
        warnings.push(format!(
            "{line}: paragraph left unchanged because rewrapping would change the rendered output"
        ));
    }
    if reverted > lines.len() {
        warnings.push(
            " document left unchanged because rewrapping would change the rendered output".into(),
        );
    }
}

fn format_stdin(cli: &Cli, settings: &Settings) -> Result<ExitCode> {
    let mut src = String::new();
    io::stdin()
        .read_to_string(&mut src)
        .context("reading stdin")?;
    let name = cli
        .stdin_filename
        .clone()
        .unwrap_or_else(|| PathBuf::from("<stdin>"));
    let syntax = settings
        .syntax
        .or_else(|| cli.stdin_filename.as_deref().and_then(|p| detect(p, true)))
        .unwrap_or(Syntax::Markdown);
    let outcome = format_text(&src, syntax, settings)?;
    let output = outcome.as_ref().map_or(src.as_str(), |o| o.output.as_str());
    if let Some(o) = &outcome {
        for w in &o.warnings {
            eprintln!("sembrance: warning: {}:{w}", name.display());
        }
    }
    let changed = output != src;
    if cli.diff {
        if changed {
            print_diff(&unified_diff(&src, output, &name)).context("writing diff")?;
        }
    } else if !cli.check {
        io::stdout().write_all(output.as_bytes())?;
    }
    Ok(if (cli.check || cli.diff) && changed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

fn format_paths(cli: &Cli, settings: &Settings) -> Result<ExitCode> {
    let files = collect_files(cli, settings)?;
    let changed = AtomicUsize::new(0);
    let errors = AtomicUsize::new(0);
    files.par_iter().for_each(
        |(path, syntax)| match process_file(path, *syntax, cli, settings) {
            Ok(Some(diff)) => {
                changed.fetch_add(1, Ordering::Relaxed);
                if cli.diff {
                    let _ = print_diff(&diff);
                } else if cli.check && !cli.quiet {
                    let _ = writeln!(io::stdout(), "would reformat {}", path.display());
                }
            }
            Ok(None) => {}
            Err(e) => {
                errors.fetch_add(1, Ordering::Relaxed);
                eprintln!("sembrance: error: {}: {e:#}", path.display());
            }
        },
    );
    let changed = changed.into_inner();
    let errors = errors.into_inner();
    if !cli.quiet {
        let verb = if cli.check || cli.diff {
            "would be reformatted"
        } else {
            "reformatted"
        };
        eprintln!(
            "{changed} file{} {verb}, {} file{} left unchanged",
            if changed == 1 { "" } else { "s" },
            files.len() - changed - errors,
            if files.len() - changed - errors == 1 {
                ""
            } else {
                "s"
            },
        );
    }
    Ok(if errors > 0 {
        ExitCode::from(2)
    } else if (cli.check || cli.diff) && changed > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

/// Returns the diff (or an empty string) if the file changed.
fn process_file(
    path: &Path,
    syntax: Syntax,
    cli: &Cli,
    settings: &Settings,
) -> Result<Option<String>> {
    let bytes = std::fs::read(path).context("reading")?;
    let Ok(src) = String::from_utf8(bytes) else {
        // Not UTF-8: not ours to touch.
        return Ok(None);
    };
    let Some(outcome) = format_text(&src, syntax, settings)? else {
        return Ok(None);
    };
    for w in &outcome.warnings {
        eprintln!("sembrance: warning: {}:{w}", path.display());
    }
    if outcome.output == src {
        return Ok(None);
    }
    if cli.diff {
        return Ok(Some(unified_diff(&src, &outcome.output, path)));
    }
    if !cli.check {
        write_atomic(path, &outcome.output).context("writing")?;
    }
    Ok(Some(String::new()))
}

fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = dir.join(format!(".{name}.sembrance-tmp"));
    std::fs::write(&tmp, text)?;
    if let Ok(meta) = std::fs::metadata(path) {
        let _ = std::fs::set_permissions(&tmp, meta.permissions());
    }
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

fn collect_files(cli: &Cli, settings: &Settings) -> Result<Vec<(PathBuf, Syntax)>> {
    let mut overrides = ignore::overrides::OverrideBuilder::new(".");
    for pat in &settings.config.exclude {
        overrides
            .add(&format!("!{pat}"))
            .with_context(|| format!("bad exclude pattern `{pat}`"))?;
    }
    let overrides = overrides.build()?;
    let mut files = Vec::new();
    for root in &cli.paths {
        if root.is_file() {
            // Named explicitly: format it whatever its name, if we can.
            let syntax = settings.syntax.or_else(|| detect(root, true));
            match syntax {
                Some(s) => files.push((root.clone(), s)),
                None => eprintln!(
                    "sembrance: warning: {}: unknown file type, skipping",
                    root.display()
                ),
            }
            continue;
        }
        if !root.exists() {
            bail!("{}: no such file or directory", root.display());
        }
        let walker = ignore::WalkBuilder::new(root)
            .overrides(overrides.clone())
            .build();
        for entry in walker {
            let entry = entry?;
            if !entry.file_type().is_some_and(|t| t.is_file()) {
                continue;
            }
            let path = entry.into_path();
            if let Some(s) = settings.syntax.or_else(|| detect(&path, false)) {
                if matches!(s, Syntax::Code(_)) && settings.comments == Comments::None {
                    continue;
                }
                files.push((path, s));
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files.dedup_by(|a, b| a.0 == b.0);
    Ok(files)
}

fn unified_diff(old: &str, new: &str, path: &Path) -> String {
    let shown = path.display().to_string();
    let name = shown.trim_start_matches("./").trim_start_matches('/');
    similar::TextDiff::from_lines(old, new)
        .unified_diff()
        .context_radius(3)
        .header(&format!("a/{name}"), &format!("b/{name}"))
        .to_string()
}

/// Write a diff to stdout, colored if stdout is a terminal that supports it
/// (honoring `NO_COLOR`, `CLICOLOR` and `CLICOLOR_FORCE`).
fn print_diff(diff: &str) -> io::Result<()> {
    let stdout = io::stdout();
    let choice = AutoStream::choice(&stdout);
    if choice == ColorChoice::Never {
        // Not through `AutoStream`, which would strip any escape sequences
        // that are part of the file's own text.
        stdout.lock().write_all(diff.as_bytes())
    } else {
        AutoStream::new(stdout.lock(), choice).write_all(colorize_diff(diff).as_bytes())
    }
}

/// Style the lines of a single file's unified diff the way `git diff` does.
fn colorize_diff(diff: &str) -> String {
    let header = Style::new().bold();
    let hunk = AnsiColor::Cyan.on_default();
    let removed = AnsiColor::Red.on_default();
    let added = AnsiColor::Green.on_default();
    let mut out = String::with_capacity(diff.len() * 2);
    for (i, line) in diff.split_inclusive('\n').enumerate() {
        let text = line.trim_end_matches(['\r', '\n']);
        // The first two lines are the `---` and `+++` file names; further
        // down, those prefixes are removed and added lines.
        let style = match text.bytes().next() {
            _ if i < 2 => header,
            Some(b'@') => hunk,
            Some(b'-') => removed,
            Some(b'+') => added,
            _ => Style::new(),
        };
        // Reset before the line ending, so no style spills onto the next line.
        out.push_str(&format!("{style}{text}{style:#}"));
        out.push_str(&line[text.len()..]);
    }
    out
}
