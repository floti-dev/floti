//! The names Floti brings along, so that nobody has to list them: the agents and
//! tools it works with. A user's own word wins over one of these.

/// None that is a common word, as these are written wherever they are said.
pub const BROUGHT: &[&str] = &[
    "Floti",
    "Claude",
    "Claude Code",
    "Codex",
    "Antigravity",
    "OpenCode",
    "Anthropic",
    "OpenAI",
    "ChatGPT",
    "GPT",
    "Gemini",
    "Sonnet",
    "Haiku",
    "Qwen",
    "llama.cpp",
    "Ollama",
    "LM Studio",
    "OpenRouter",
    "Hugging Face",
    "GitHub",
    "Tailscale",
    "VS Code",
];

/// Real words a sound or a letter away from one of [`BROUGHT`], which are never
/// taken for it.
pub const OTHER_WORDS: &[&str] = &["entropic"];

/// People's names that are such, which are left alone where they have their
/// capital, also at a sentence's start.
pub const OTHER_NAMES: &[&str] = &["claudia", "claudio", "clyde", "heiko", "kwan"];
