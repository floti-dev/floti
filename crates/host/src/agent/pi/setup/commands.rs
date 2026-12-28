//! Pi's own commands, as the Pi page and the agents' tools run them, and the
//! providers they sign in to.

use std::ffi::OsString;
use std::path::Path;

use floti_protocol::channels::pi_setup::PiRun;

use crate::agent::pi::extension::llama;

/// Pi's own server, llama.cpp's router: a provider, never an entry of
/// `models.json`, and one `pi auth` does not know (`extension::llama`).
pub const LLAMA_CPP: &str = "llama.cpp";

/// The providers a list shows before the rest.
pub const COMMON: [&str; 7] = [
    "anthropic",
    "openai-codex",
    "openai",
    "github-copilot",
    "google",
    "openrouter",
    LLAMA_CPP,
];

/// The providers Pi 1.12 has (its `pi-ai/dist/providers`), with the names it
/// gives them. One a later Pi adds is listed by its id once it is signed in.
pub const PROVIDERS: [(&str, &str); 45] = [
    ("anthropic", "Anthropic"),
    ("openai-codex", "OpenAI Codex"),
    ("openai", "OpenAI"),
    ("github-copilot", "GitHub Copilot"),
    ("google", "Google"),
    ("openrouter", "OpenRouter"),
    (LLAMA_CPP, "llama.cpp"),
    ("amazon-bedrock", "Amazon Bedrock"),
    ("ant-ling", "Ant Ling"),
    ("azure", "Azure"),
    ("baseten", "Baseten"),
    ("cerebras", "Cerebras"),
    ("cloudflare-ai-gateway", "Cloudflare AI Gateway"),
    ("cloudflare-workers-ai", "Cloudflare Workers AI"),
    ("deepseek", "DeepSeek"),
    ("fireworks", "Fireworks"),
    ("google-ai-ultra", "Google AI Ultra plan"),
    ("google-vertex", "Google Vertex AI"),
    ("groq", "Groq"),
    ("huggingface", "Hugging Face"),
    ("kimi-coding", "Kimi For Coding"),
    ("meta", "Meta"),
    ("minimax", "MiniMax"),
    ("minimax-cn", "MiniMax CN"),
    ("mistral", "Mistral"),
    ("moonshotai", "Moonshot AI"),
    ("moonshotai-cn", "Moonshot AI CN"),
    ("nvidia", "NVIDIA"),
    ("opencode", "OpenCode Zen"),
    ("opencode-go", "OpenCode Go"),
    ("qwen-token-plan", "Qwen Token Plan Team"),
    ("qwen-token-plan-cn", "Qwen Token Plan Team CN"),
    ("qwen-token-plan-individual", "Qwen Token Plan Individual"),
    (
        "qwen-token-plan-individual-cn",
        "Qwen Token Plan Individual CN",
    ),
    ("radius", "Radius"),
    ("together", "Together"),
    ("typesafe", "TypeSafe"),
    ("vercel-ai-gateway", "Vercel AI Gateway"),
    ("xai", "xAI"),
    ("xiaomi", "Xiaomi"),
    ("xiaomi-token-plan-ams", "Xiaomi Token Plan AMS"),
    ("xiaomi-token-plan-cn", "Xiaomi Token Plan CN"),
    ("xiaomi-token-plan-sgp", "Xiaomi Token Plan SGP"),
    ("zai", "Z.AI"),
    ("zai-coding-cn", "Z.AI Coding CN"),
];

/// The arguments of `run`, or why it is not run. llama.cpp is set up with the
/// extension at `llama`.
pub fn arguments(run: &PiRun, llama: &Path) -> Result<Vec<OsString>, String> {
    let words = |words: &[&str]| Ok(words.iter().map(OsString::from).collect());
    match run {
        PiRun::SignIn { provider } if provider == LLAMA_CPP => Ok(llama::set_up_args(llama)),
        PiRun::SignIn { provider } => {
            let known = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_');
            if provider.is_empty() || provider.starts_with('-') || !provider.chars().all(known) {
                return Err("That is no provider of Pi's.".to_owned());
            }
            words(&["auth", "login", provider])
        }
        PiRun::Install { source } => words(&["install", package(source)?]),
        PiRun::Remove { source } => words(&["remove", package(source)?]),
        PiRun::UpdatePackages => words(&["update", "--extensions"]),
        PiRun::RefreshModels => words(&["update", "--models"]),
    }
}

/// A package's source, which Pi would otherwise take for a flag.
fn package(source: &str) -> Result<&str, String> {
    let source = source.trim();
    if source.is_empty() || source.starts_with('-') || source.contains(char::is_control) {
        return Err("Type a package as a path, or npm: or git: and its name.".to_owned());
    }
    Ok(source)
}

/// Whether `id` is a provider Pi has without any file.
pub fn is_own(id: &str) -> bool {
    PROVIDERS.iter().any(|(own, _)| *own == id)
}

/// The package `source` names for somebody in `folder`, as Pi takes it from
/// any folder.
pub fn package_from(source: &str, folder: &Path) -> String {
    if source.starts_with('~') {
        return source.to_owned();
    }
    crate::agent::pi::packages::from_anywhere(source, folder)
}

/// `source` with a `~` it begins with written out.
pub fn package_from_home(source: &str, home: &Path) -> String {
    match source.trim().strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            let path = home.join(rest.trim_start_matches(['/', '\\']));
            path.to_string_lossy().into_owned()
        }
        _ => source.to_owned(),
    }
}

/// Whether it asks something or takes a while, so that a person watches it.
pub fn is_watched(run: &PiRun) -> bool {
    matches!(
        run,
        PiRun::SignIn { .. } | PiRun::Install { .. } | PiRun::UpdatePackages
    )
}

/// What Pi said of `auth check`: whether the provider is signed in, or
/// `None` where it could not say.
pub fn readiness(code: Option<i32>, stdout: &str) -> Option<bool> {
    #[derive(serde::Deserialize)]
    struct Said {
        status: String,
    }
    let said: Said = serde_json::from_str(stdout.trim()).ok()?;
    match (code, said.status.as_str()) {
        (Some(0), "ready") => Some(true),
        (Some(1), "not_ready") => Some(false),
        _ => None,
    }
}

/// The last thing Pi said when it failed, as a sentence.
pub fn failure(stdout: &str, stderr: &str) -> String {
    let last = |text: &str| {
        text.lines()
            .map(str::trim)
            .rfind(|line| !line.is_empty())
            .map(str::to_owned)
    };
    last(stderr)
        .or_else(|| last(stdout))
        .unwrap_or_else(|| "Pi stopped and did not say why.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_takes_no_flag_for_a_name() {
        let extension = Path::new("/a b/llama.ts");
        let sign_in = |provider: &str| {
            let provider = provider.to_owned();
            arguments(&PiRun::SignIn { provider }, extension)
        };
        assert_eq!(
            sign_in("openai-codex").unwrap(),
            ["auth", "login", "openai-codex"]
        );
        // `pi auth login` refuses this one.
        assert_eq!(sign_in(LLAMA_CPP).unwrap(), llama::set_up_args(extension));
        for wrong in ["", "--api-key", "a b", "a;b"] {
            assert!(sign_in(wrong).is_err(), "{wrong}");
        }
        for wrong in [" ", "-l", "npm:a\nb"] {
            let source = wrong.to_owned();
            assert!(
                arguments(&PiRun::Install { source }, extension).is_err(),
                "{wrong}"
            );
        }
    }

    #[test]
    fn only_a_plain_answer_says_whether_a_provider_is_signed_in() {
        assert_eq!(readiness(Some(0), "{\"status\":\"ready\"}\n"), Some(true));
        assert_eq!(
            readiness(Some(1), "{\"status\":\"not_ready\"}"),
            Some(false)
        );
        assert_eq!(readiness(Some(2), "{\"status\":\"invalid\"}"), None);
        assert_eq!(readiness(Some(1), "Unknown command"), None);
    }

    #[test]
    fn every_provider_shown_first_is_one_of_pis() {
        for id in COMMON {
            assert!(PROVIDERS.iter().any(|(known, _)| *known == id), "{id}");
        }
    }
}
