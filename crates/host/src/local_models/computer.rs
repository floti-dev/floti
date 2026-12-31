//! What of the computer models run on: which card, how much memory, and
//! whether a model fits. An estimate for a list of models; what is really
//! loaded where is llama.cpp's to work out from the memory free then.

use floti_protocol::channels::local_models::{
    LocalModelCard, LocalModelComputer, LocalModelFit, LocalModelOptions,
};
use floti_protocol::channels::workspace::{HostSettings, LOCAL_MODEL_CARD_NONE};

use crate::platform::cores::{Cores, Processors};
use crate::platform::graphics::{Card, Cuda, Graphics};
use crate::platform::memory::Memory;
use crate::platform::{cores, graphics, memory};

/// What was read of the computer. `None` is what could not be.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hardware {
    pub cards: Option<Vec<Card>>,
    pub memory: Option<u64>,
    pub cores: Option<Cores>,
}

impl Hardware {
    /// This computer. It can take seconds.
    pub fn read() -> Self {
        Self {
            cards: graphics::Native.cards(),
            memory: memory::Native.total(),
            cores: cores::Native.cores(),
        }
    }

    pub fn cards(&self) -> &[Card] {
        self.cards.as_deref().unwrap_or_default()
    }
}

/// The memory left on a card, which is also what llama.cpp leaves by itself.
pub const CARD_ROOM: u64 = 1 << 30;

/// An id for each card, made of its name, so it is the same after a restart.
/// Of cards with one name, the second has a 2 after it.
pub fn card_ids(cards: &[Card]) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for card in cards {
        let mut id = String::new();
        for c in card.name.chars().take(80) {
            if c.is_ascii_alphanumeric() {
                id.push(c.to_ascii_lowercase());
            } else if !id.is_empty() && !id.ends_with('-') {
                id.push('-');
            }
        }
        let name = match id.trim_end_matches('-') {
            "" => "card",
            name => name,
        };
        let mut id = name.to_owned();
        // `automatic` and `none` are words of the setting's own.
        let mut number = if matches!(name, "automatic" | "none") {
            1
        } else {
            0
        };
        while number == 1 || ids.contains(&id) {
            number = number.max(1) + 1;
            id = format!("{name}-{number}");
        }
        ids.push(id);
    }
    ids
}

/// Whether models can run on a card. What is not known of it counts for it.
fn is_usable(card: &Card) -> bool {
    card.metal == Some(true) || matches!(card.cuda, Cuda::Runs { .. }) || card.vulkan != Some(false)
}

/// The card `setting` chooses, by its place in `cards`. One that is not there
/// any more is chosen by itself: the usable card with the most memory of its
/// own. Graphics that work in the computer's memory are not faster than the
/// processor there, but an Apple processor's are.
pub fn chosen(cards: &[Card], setting: &str) -> Option<usize> {
    if setting == LOCAL_MODEL_CARD_NONE {
        return None;
    }
    let named = card_ids(cards).iter().position(|id| id == setting);
    named.or_else(|| {
        let own = |card: &Card| card.shares_memory != Some(true) || card.metal == Some(true);
        cards
            .iter()
            .enumerate()
            .filter(|(_, card)| own(card) && is_usable(card))
            // The first of the largest.
            .min_by_key(|(_, card)| std::cmp::Reverse(card.memory.unwrap_or_default()))
            .map(|(at, _)| at)
    })
}

/// The most of the computer's memory models take where nothing is set: a
/// quarter stays for everything else.
pub(super) fn memory_by_itself(total: u64) -> u64 {
    total / 4 * 3
}

/// The computer as clients are told of it.
pub fn told(hardware: &Hardware, settings: &HostSettings) -> LocalModelComputer {
    let cards = hardware.cards();
    let ids = card_ids(cards);
    LocalModelComputer {
        card: chosen(cards, &settings.local_model_card).map(|at| ids[at].clone()),
        card_known: hardware.cards.is_some(),
        cards: ids
            .into_iter()
            .zip(cards)
            .map(|(id, card)| LocalModelCard {
                id,
                name: card.name.clone(),
                bytes: card.memory,
            })
            .collect(),
        memory: hardware.memory,
        memory_limit: settings.local_model_memory_limit,
    }
}

/// Where a model of `bytes` would run.
pub fn fit(
    bytes: u64,
    options: Option<&LocalModelOptions>,
    hardware: &Hardware,
    settings: &HostSettings,
) -> LocalModelFit {
    // What it works with beside its own size.
    let needs = bytes.saturating_add(bytes / 10);
    let card = chosen(hardware.cards(), &settings.local_model_card)
        .map(|at| &hardware.cards()[at])
        // Graphics in the computer's memory have no room of their own.
        .filter(|card| card.shares_memory != Some(true) || card.metal == Some(true));
    let holds = card.and_then(|card| {
        let limit = options.and_then(|options| options.card_limit);
        let all = card.memory.map(|all| all.saturating_sub(CARD_ROOM));
        match (limit, all) {
            (Some(limit), Some(all)) => Some(limit.min(all)),
            (limit, all) => limit.or(all),
        }
    });
    if holds.is_some_and(|holds| needs <= holds) {
        return LocalModelFit::Card;
    }
    let card_unknown = match card {
        Some(_) => holds.is_none(),
        None => hardware.cards.is_none() && settings.local_model_card != LOCAL_MODEL_CARD_NONE,
    };
    let limit = options
        .and_then(|options| options.memory_limit)
        .or(settings.local_model_memory_limit);
    let memory = match (limit, hardware.memory) {
        (Some(limit), Some(total)) => Some(limit.min(total)),
        (limit, total) => limit.or(total.map(memory_by_itself)),
    };
    let (Some(memory), false) = (memory, card_unknown) else {
        return LocalModelFit::Unknown;
    };
    let holds = holds.unwrap_or_default();
    let shares = card.is_some_and(|card| card.shares_memory == Some(true));
    let both = if shares {
        memory.max(holds)
    } else {
        memory.saturating_add(holds)
    };
    if needs <= both {
        LocalModelFit::Partly
    } else {
        LocalModelFit::TooBig
    }
}
