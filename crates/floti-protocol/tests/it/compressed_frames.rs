//! Frames where both sides named the capability to compress them.

use floti_protocol::message::StreamData;
use floti_protocol::{
    Bytes, Capability, FrameDecoder, Framing, Message, ProtocolError, encode_frame,
};

fn output(data: Vec<u8>) -> Message {
    Message::StreamData(StreamData {
        stream: 1,
        data: Bytes(data),
    })
}

/// Bytes that no compression makes shorter.
fn noise(len: usize) -> Vec<u8> {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    std::iter::repeat_with(|| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state.to_le_bytes()[0]
    })
    .take(len)
    .collect()
}

#[test]
fn frames_are_compressed_only_where_the_welcome_names_it() {
    assert_eq!(Framing::agreed(&[]), Framing::Plain);
    assert_eq!(Framing::agreed(&[Capability::Terminal]), Framing::Plain);
    assert_eq!(
        Framing::agreed(&[Capability::Terminal, Capability::Compressed]),
        Framing::Compressed
    );
    let long = output(vec![b'a'; 4096]);
    assert_eq!(
        Framing::Plain.encode(&long).unwrap(),
        encode_frame(&long).unwrap()
    );
}

#[test]
fn a_long_message_is_sent_shorter_and_one_that_would_not_be_is_sent_as_it_is() {
    let long = output(vec![b'a'; 64 * 1024]);
    let (short, noisy) = (output(vec![b'a'; 500]), output(noise(64 * 1024)));
    let mut decoder = FrameDecoder::new();
    decoder.reads(Framing::Compressed);
    let mut sent = Vec::new();
    for message in [&long, &short, &noisy, &long] {
        sent.extend_from_slice(&Framing::Compressed.encode(message).unwrap());
    }
    assert!(Framing::Compressed.encode(&long).unwrap().len() < 1024);
    for message in [&short, &noisy] {
        assert_eq!(
            Framing::Compressed.encode(message).unwrap(),
            encode_frame(message).unwrap()
        );
    }
    // However the bytes are split.
    let mut read = Vec::new();
    for bytes in sent.chunks(777) {
        decoder.push(bytes);
        read.extend(decoder.drain().unwrap());
    }
    assert_eq!(read, [long.clone(), short, noisy, long]);
    assert_eq!(decoder.finish(), Ok(()));
}

#[test]
fn a_compressed_frame_nobody_agreed_to_is_over_the_limit() {
    let mut decoder = FrameDecoder::new();
    decoder.push(&Framing::Compressed.encode(&output(vec![0; 4096])).unwrap());
    assert!(matches!(
        decoder.next_message(),
        Err(ProtocolError::FrameTooLarge { .. })
    ));
}

#[test]
fn a_body_that_does_not_inflate_is_skipped() {
    let next = output(vec![b'a'; 4096]);
    let mut decoder = FrameDecoder::new();
    decoder.reads(Framing::Compressed);
    // A block of the one kind deflate does not have.
    decoder.push(&(1_u32 << 31 | 2).to_be_bytes());
    decoder.push(&[0xff, 0xff]);
    decoder.push(&Framing::Compressed.encode(&next).unwrap());
    assert!(matches!(
        decoder.next_message(),
        Err(ProtocolError::Malformed(_))
    ));
    assert_eq!(decoder.next_message(), Ok(Some(next)));
}
