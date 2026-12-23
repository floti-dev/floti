//! Made-up pictures: what a reader looks at of one, with no real image in
//! them.

/// The start of a PNG of `width` by `height` pixels.
pub fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes.extend(b"\x08\x02\0\0\0");
    bytes
}

/// The start of a JPEG of `width` by `height` pixels whose camera wrote
/// `before` bytes ahead of its size.
pub fn jpeg(width: u16, height: u16, before: u16) -> Vec<u8> {
    let mut bytes = b"\xff\xd8\xff\xe1".to_vec();
    bytes.extend((before + 2).to_be_bytes());
    bytes.resize(bytes.len() + usize::from(before), 0);
    // A table and a filling byte, then the frame.
    bytes.extend(b"\xff\xdb\0\x04\0\0\xff\xff\xc2\0\x0b\x08");
    bytes.extend(height.to_be_bytes());
    bytes.extend(width.to_be_bytes());
    bytes.extend(b"\x01\x01\x11\0\xff\xda");
    bytes
}
