use crate::{
    Client,
    cases::{self, Case, Loaded},
    config::{ClientConfig, Values},
    interrupt::{self, interrupted},
    parse, proc,
    report::{PLAN, Plan, SUFFIX, report, transcript_paths, write_json},
    sandbox::{TempDir, copy_fixture, server_version},
    sanitize::Sanitizer,
    score::is_quota,
    transcript::Transcript,
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant},
};

const DATA_LABEL: &str = "synthetic fixture evaluations/fixtures/openforge";

#[derive(clap::Args)]
pub struct RunArgs {
    #[arg(long)]
    client: Client,
    /// Run only this case.
    #[arg(long = "case")]
    case_id: Option<String>,
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=8))]
    jobs: u8,
    /// Seconds per case.
    #[arg(long, default_value_t = 300, value_parser = clap::value_parser!(u64).range(1..))]
    timeout: u64,
    /// Path to the oss-agent-toolkit-mcp binary.
    #[arg(long)]
    server: PathBuf,
    /// Override the client template's default model.
    #[arg(long)]
    model: Option<String>,
    #[arg(long)]
    out: Option<PathBuf>,
}

struct Context<'a> {
    root: &'a Path,
    args: &'a RunArgs,
    loaded: &'a Loaded,
    config: ClientConfig,
    server: PathBuf,
    base: Transcript,
}

impl Context<'_> {
    fn run_case(&self, case: &Case) -> Result<Transcript, String> {
        let temp = TempDir::new()?;
        let work = temp.0.join("work");
        let openforge = temp.0.join("openforge");
        fs::create_dir(&work).map_err(|e| e.to_string())?;
        copy_fixture(&self.root.join(&self.loaded.suite.fixture), &openforge)?;
        let prompt = self.loaded.prompt(case);
        let values = Values {
            prompt: &prompt,
            server: &self.server.to_string_lossy(),
            openforge: &openforge.to_string_lossy(),
            tmpdir: &temp.0.to_string_lossy(),
            model: self.base.requested_model.as_deref(),
        };
        self.config.write_files(&values, &temp.0)?;

        let mut command = Command::new(&self.config.program);
        command.args(self.config.argv(&values)).current_dir(&work);
        // The inherited values could point back into the toolkit checkout.
        command.env("PWD", &work).env_remove("OLDPWD");
        for name in &self.config.env_remove {
            command.env_remove(name);
        }
        for (name, value) in &self.config.env {
            command.env(name, values.render(value));
        }

        let mut run = Transcript {
            case_id: case.id.clone(),
            date: jiff::Timestamp::now()
                .strftime("%Y-%m-%dT%H:%M:%SZ")
                .to_string(),
            ..self.base_copy()
        };
        let started = Instant::now();
        match proc::run(&mut command, Duration::from_secs(self.args.timeout)) {
            Ok(captured) => {
                parse::parse(self.config.format, &captured.stdout, &mut run);
                run.exit_code = captured.exit_code;
                run.timed_out = captured.timed_out;
                run.stderr_tail.push_str(&stderr_excerpt(&captured.stderr));
            }
            Err(error) => run.spawn_error = Some(error),
        }
        run.duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

        let mut clean = Sanitizer::default();
        clean.path(&temp.0, "<tmp>");
        clean.path(&self.server, "<server>");
        clean.path(self.root, "<toolkit>");
        if let Some(home) = env::var_os("HOME") {
            clean.path(Path::new(&home), "<home>");
        }
        let mut value = serde_json::to_value(&run).map_err(|e| e.to_string())?;
        clean.value(&mut value);
        serde_json::from_value(value).map_err(|e| e.to_string())
    }

    fn base_copy(&self) -> Transcript {
        Transcript {
            client: self.base.client.clone(),
            client_version: self.base.client_version.clone(),
            template_verified: self.base.template_verified,
            requested_model: self.base.requested_model.clone(),
            server_version: self.base.server_version.clone(),
            cases_hash: self.base.cases_hash.clone(),
            assets_hash: self.base.assets_hash.clone(),
            data: self.base.data.clone(),
            ..Transcript::default()
        }
    }
}

/// The last lines, plus any earlier quota notice that would otherwise be cut.
fn stderr_excerpt(stderr: &str) -> String {
    let lines: Vec<&str> = stderr.lines().collect();
    let cut = lines.len().saturating_sub(20);
    let notices = lines[..cut].iter().filter(|line| is_quota(line)).take(5);
    notices
        .chain(&lines[cut..])
        .copied()
        .collect::<Vec<_>>()
        .join("\n")
}

fn client_version(config: &ClientConfig) -> String {
    let mut command = Command::new(&config.program);
    command.args(&config.version_args);
    match proc::run(&mut command, Duration::from_secs(20)) {
        Ok(out) if out.exit_code == Some(0) => {
            out.stdout.lines().next().unwrap_or("unknown").to_string()
        }
        _ => "unknown".into(),
    }
}

pub fn run(root: &Path, args: &RunArgs) -> Result<bool, String> {
    let root = fs::canonicalize(root).map_err(|e| format!("--root: {e}"))?;
    let loaded = cases::load(&root)?;
    let selected: Vec<&Case> = loaded
        .suite
        .cases
        .iter()
        .filter(|c| args.case_id.as_ref().is_none_or(|id| *id == c.id))
        .collect();
    if selected.is_empty() {
        return Err("no case matches --case".into());
    }
    let config = ClientConfig::load(&root, args.client.name())?;
    if !config.verified {
        eprintln!("warning: the {} template is unverified", args.client.name());
    }
    interrupt::install()?;
    let server = fs::canonicalize(&args.server).map_err(|e| format!("--server: {e}"))?;
    // Clients get a private copy, so no argument points into a checkout. It is
    // made before any worker spawns, so no child inherits its write handle.
    let shared = TempDir::new()?;
    let private_server = shared.0.join("mcp-server");
    fs::copy(&server, &private_server).map_err(|e| format!("--server: {e}"))?;
    let base = Transcript {
        client: args.client.name().into(),
        client_version: client_version(&config),
        template_verified: config.verified,
        requested_model: args.model.clone().or_else(|| config.default_model.clone()),
        server_version: server_version(&server, &root.join(&loaded.suite.fixture))?,
        cases_hash: loaded.cases_hash.clone(),
        assets_hash: loaded.assets_hash.clone(),
        data: DATA_LABEL.into(),
        ..Transcript::default()
    };
    let out = args.out.clone().unwrap_or_else(|| {
        let stamp = jiff::Timestamp::now().strftime("%Y%m%dT%H%M%SZ");
        root.join(format!("evaluations/runs/{}-{stamp}", args.client.name()))
    });
    fs::create_dir_all(&out).map_err(|e| format!("--out: {e}"))?;
    if !transcript_paths(&out)?.is_empty() || out.join(PLAN).exists() {
        return Err("--out already holds a run; use an empty directory".into());
    }
    let plan = Plan {
        client: args.client.name().into(),
        partial: selected.len() != loaded.suite.cases.len(),
        cases: selected.iter().map(|c| c.id.clone()).collect(),
    };
    write_json(&out.join(PLAN), &plan)?;

    let context = Context {
        root: &root,
        args,
        loaded: &loaded,
        config,
        server: private_server,
        base,
    };
    let next = AtomicUsize::new(0);
    let failures: Vec<String> = thread::scope(|scope| {
        let workers: Vec<_> = (0..args.jobs)
            .map(|_| {
                scope.spawn(|| {
                    while let Some(case) = selected.get(next.fetch_add(1, Ordering::SeqCst)) {
                        if interrupted() {
                            break;
                        }
                        let path = out.join(format!("{}{SUFFIX}", case.id));
                        let run = context
                            .run_case(case)
                            .map_err(|e| format!("{}: {e}", case.id))?;
                        // A client killed by the interrupt is not a result.
                        if interrupted() {
                            break;
                        }
                        write_json(&path, &run)?;
                        eprintln!("finished {}", case.id);
                    }
                    Ok::<(), String>(())
                })
            })
            .collect();
        workers
            .into_iter()
            .filter_map(|w| match w.join() {
                Ok(result) => result.err(),
                Err(_) => Some("worker panicked".into()),
            })
            .collect()
    });
    if interrupted() {
        return Err("interrupted; clients stopped, the run is incomplete".into());
    }
    if !failures.is_empty() {
        return Err(failures.join("; "));
    }
    report(&loaded, &out)
}
