//! A small file a model finder takes for a language model.

const UINT32: u32 = 4;
const STRING: u32 = 8;

fn text(bytes: &mut Vec<u8>, text: &str) {
    bytes.extend((text.len() as u64).to_le_bytes());
    bytes.extend(text.as_bytes());
}

/// A GGUF model called `name`, of `llama.cpp`'s file type `file_type` (15 is
/// `Q4_K_M`), trained with 40960 tokens of context. It holds no model.
pub fn gguf_model(name: &str, file_type: u32) -> Vec<u8> {
    let mut bytes = b"GGUF".to_vec();
    bytes.extend(3u32.to_le_bytes());
    bytes.extend(1u64.to_le_bytes());
    bytes.extend(4u64.to_le_bytes());
    for (key, value) in [("general.architecture", "qwen3"), ("general.name", name)] {
        text(&mut bytes, key);
        bytes.extend(STRING.to_le_bytes());
        text(&mut bytes, value);
    }
    for (key, value) in [
        ("general.file_type", file_type),
        ("qwen3.context_length", 40960),
    ] {
        text(&mut bytes, key);
        bytes.extend(UINT32.to_le_bytes());
        bytes.extend(value.to_le_bytes());
    }
    // One tensor of one number.
    text(&mut bytes, "tensor");
    bytes.extend(1u32.to_le_bytes());
    bytes.extend(1u64.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    bytes.extend(0u64.to_le_bytes());
    bytes.resize(bytes.len().next_multiple_of(32) + 4, 0);
    bytes
}
